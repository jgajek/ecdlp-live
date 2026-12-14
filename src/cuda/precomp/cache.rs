//! Versioned, integrity-checked public generator tables. A cache is only an
//! acceleration hint: every loaded table is sampled on the original curve and
//! every resulting logarithm is checked there before a proof is signed.
use super::*;
use std::{fs::OpenOptions, io::Read};

const MAGIC: &[u8; 8] = b"ECDLPTB1";
const HEADER_LEN: usize = 8 + 32 + 4 + 4 + 4;
const ROW_BYTES: usize = 16;
const CHUNK_ROWS: usize = 1 << 20;

fn feed_u(hasher: &mut Sha256, value: U) {
    for limb in value.0 {
        hasher.update(limb.to_le_bytes());
    }
}

fn identity(engine: &Prepared, id: CurveId, jumps: &[Walk]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"ecdlp-live/public-generator-table/v1\0");
    hasher.update(id.as_str().as_bytes());
    hasher.update([0]);
    hasher.update(SEED.to_le_bytes());
    hasher.update(engine.goal.to_le_bytes());
    hasher.update(engine.slots.to_le_bytes());
    hasher.update(engine.dp.to_le_bytes());
    // A changed walk, field implementation or GPU ABI cannot silently reuse
    // endpoints produced by a previous kernel.
    for source in [
        include_str!("../../cuda_kernel.cu"),
        include_str!("../l2_kernel.cu"),
        include_str!("../bsgs_kernel.cu"),
        include_str!("../precomp_kernel.cu"),
    ] {
        hasher.update(source.as_bytes());
    }
    let p = engine.reference.params;
    for value in [p.p, p.n, p.one, p.curve_a, p.r2] {
        feed_u(&mut hasher, value);
    }
    hasher.update(p.n0.to_le_bytes());
    for value in [
        &engine.reference.c.p,
        &engine.reference.c.a,
        &engine.reference.c.b,
        &engine.reference.c.n,
        &engine.reference.c.gx,
        &engine.reference.c.gy,
    ] {
        let bytes = value.to_bytes_le();
        hasher.update((bytes.len() as u32).to_le_bytes());
        hasher.update(bytes);
    }
    for jump in jumps {
        for value in [jump.x, jump.y, jump.a, jump.b] {
            feed_u(&mut hasher, value);
        }
    }
    hasher.finalize().into()
}

fn header(identity: [u8; 32], goal: u32, slots: u32, dp: u32) -> [u8; HEADER_LEN] {
    let mut bytes = [0u8; HEADER_LEN];
    bytes[..8].copy_from_slice(MAGIC);
    bytes[8..40].copy_from_slice(&identity);
    bytes[40..44].copy_from_slice(&goal.to_le_bytes());
    bytes[44..48].copy_from_slice(&slots.to_le_bytes());
    bytes[48..52].copy_from_slice(&dp.to_le_bytes());
    bytes
}

fn encode_rows(keys: &[u32], values: &[U]) -> Result<Vec<u8>> {
    if keys.len() != values.len() {
        return Err("precomputed cache row array lengths differ".into());
    }
    let mut bytes = Vec::with_capacity(keys.len() * ROW_BYTES);
    for (key, value) in keys.iter().zip(values) {
        bytes.extend_from_slice(&key.to_le_bytes());
        for limb in value.0 {
            bytes.extend_from_slice(&limb.to_le_bytes());
        }
    }
    Ok(bytes)
}

fn decode_rows(bytes: &[u8]) -> Result<(Vec<u32>, Vec<U>)> {
    if !bytes.len().is_multiple_of(ROW_BYTES) {
        return Err("precomputed cache contains a partial row".into());
    }
    let mut keys = Vec::with_capacity(bytes.len() / ROW_BYTES);
    let mut values = Vec::with_capacity(bytes.len() / ROW_BYTES);
    for row in bytes.as_chunks::<ROW_BYTES>().0 {
        let word = |offset: usize| u32::from_le_bytes(row[offset..offset + 4].try_into().unwrap());
        keys.push(word(0));
        values.push(U([word(4), word(8), word(12)]));
    }
    Ok((keys, values))
}

fn expected_len(slots: u32) -> Result<u64> {
    u64::from(slots)
        .checked_mul(ROW_BYTES as u64)
        .and_then(|n| n.checked_add(HEADER_LEN as u64 + 32))
        .ok_or_else(|| "precomputed cache length overflow".into())
}

fn write_stream(
    writer: &mut impl Write,
    prefix: [u8; HEADER_LEN],
    slots: u32,
    mut read_rows: impl FnMut(usize, usize) -> Result<(Vec<u32>, Vec<U>)>,
) -> Result<()> {
    let mut hasher = Sha256::new();
    writer.write_all(&prefix)?;
    hasher.update(prefix);
    for start in (0..slots as usize).step_by(CHUNK_ROWS) {
        let end = (start + CHUNK_ROWS).min(slots as usize);
        let (keys, values) = read_rows(start, end)?;
        if keys.len() != end - start {
            return Err("precomputed cache supplied the wrong row count".into());
        }
        let rows = encode_rows(&keys, &values)?;
        hasher.update(&rows);
        writer.write_all(&rows)?;
    }
    writer.write_all(&hasher.finalize())?;
    Ok(())
}

fn read_stream(
    reader: &mut impl Read,
    wanted: [u8; HEADER_LEN],
    slots: u32,
    mut write_rows: impl FnMut(usize, usize, &[u32], &[U]) -> Result<()>,
) -> Result<()> {
    let mut prefix = [0u8; HEADER_LEN];
    reader.read_exact(&mut prefix)?;
    if prefix != wanted {
        return Err("precomputed cache identity, curve or geometry does not match".into());
    }
    let mut hasher = Sha256::new();
    hasher.update(prefix);
    for start in (0..slots as usize).step_by(CHUNK_ROWS) {
        let end = (start + CHUNK_ROWS).min(slots as usize);
        let mut rows = vec![0u8; (end - start) * ROW_BYTES];
        reader.read_exact(&mut rows)?;
        hasher.update(&rows);
        let (keys, values) = decode_rows(&rows)?;
        write_rows(start, end, &keys, &values)?;
    }
    let mut checksum = [0u8; 32];
    reader.read_exact(&mut checksum)?;
    let digest: [u8; 32] = hasher.finalize().into();
    if digest != checksum {
        return Err("precomputed cache checksum mismatch".into());
    }
    let mut extra = [0u8; 1];
    if reader.read(&mut extra)? != 0 {
        return Err("precomputed cache has trailing data".into());
    }
    Ok(())
}

pub(super) fn save(engine: &Prepared, path: &Path, id: CurveId, jumps: &[Walk]) -> Result<()> {
    if path.exists() {
        return Err("refusing to overwrite an existing public table cache".into());
    }
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }
    // The caller holds the cache lock. A prior interrupted snapshot is never
    // promoted, and this attempt can replace only that unfinished sidecar.
    let temporary = crate::runtime::sidecar(path, ".tmp");
    if temporary.exists() {
        fs::remove_file(&temporary)?;
    }
    let result = (|| -> Result<()> {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        let mut writer = BufWriter::new(file);
        let prefix = header(
            identity(engine, id, jumps),
            engine.goal,
            engine.slots,
            engine.dp,
        );
        write_stream(&mut writer, prefix, engine.slots, |start, end| {
            let keys = engine
                .device
                .stream
                .clone_dtoh(&engine.keys.slice(start..end))?;
            let stride = engine.value_words as usize;
            let words = engine
                .device
                .stream
                .clone_dtoh(&engine.values.slice(start * stride..end * stride))?;
            engine.device.stream.synchronize()?;
            let values = keys
                .iter()
                .enumerate()
                .map(|(i, &key)| {
                    unpack_value(
                        key,
                        &words[i * stride..(i + 1) * stride],
                        engine.value_words,
                    )
                })
                .collect();
            Ok((keys, values))
        })?;
        writer.flush()?;
        writer.get_ref().sync_all()?;
        drop(writer);
        // Hard-link publication is atomic and refuses to replace a cache
        // another process supplied outside the advisory lock.
        fs::hard_link(&temporary, path)?;
        fs::remove_file(&temporary)?;
        crate::runtime::sync_parent(path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

pub(super) fn load(engine: &mut Prepared, path: &Path, id: CurveId, jumps: &[Walk]) -> Result<()> {
    let file = File::open(path)?;
    if file.metadata()?.len() != expected_len(engine.slots)? {
        return Err("precomputed cache has the wrong byte length".into());
    }
    let mut reader = BufReader::new(file);
    let wanted = header(
        identity(engine, id, jumps),
        engine.goal,
        engine.slots,
        engine.dp,
    );
    read_stream(
        &mut reader,
        wanted,
        engine.slots,
        |start, end, keys, values| {
            let stride = engine.value_words as usize;
            let mut words = Vec::with_capacity((end - start) * stride);
            for (&key, &value) in keys.iter().zip(values) {
                words.extend(pack_value(key, value, engine.value_words)?);
            }
            engine
                .device
                .stream
                .memcpy_htod(keys, &mut engine.keys.slice_mut(start..end))?;
            engine.device.stream.memcpy_htod(
                &words,
                &mut engine.values.slice_mut(start * stride..end * stride),
            )?;
            engine.device.stream.synchronize()?;
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn rows_round_trip_all_coefficient_limbs() {
        let keys = [u32::MAX, 0, 0x9876_5432];
        let values = [
            U([0, 0, 0]),
            U([1, 2, 3]),
            U([0x89ab_cdef, 0x0123_4567, 0x8000_0001]),
        ];
        let bytes = encode_rows(&keys, &values).unwrap();
        assert_eq!(bytes.len(), 3 * ROW_BYTES);
        assert_eq!(
            decode_rows(&bytes).unwrap(),
            (keys.to_vec(), values.to_vec())
        );
        assert!(decode_rows(&bytes[..bytes.len() - 1]).is_err());
    }

    #[test]
    fn header_binds_geometry_and_length() {
        let identity = [7u8; 32];
        let bytes = header(identity, 1024, 2048, 12);
        assert_eq!(&bytes[..8], MAGIC);
        assert_eq!(&bytes[8..40], &identity);
        assert_ne!(bytes, header(identity, 1024, 2048, 11));
        assert_eq!(
            expected_len(2048).unwrap(),
            HEADER_LEN as u64 + 2048 * 16 + 32
        );
    }

    #[test]
    fn streamed_cache_rejects_corruption_and_wrong_identity() {
        let keys = [u32::MAX, 19, 0x7654_3210];
        let values = [U([0, 0, 0]), U([1, 2, 3]), U([4, 5, 0x8000_0001])];
        let prefix = header([42u8; 32], 2, 3, 4);
        let mut bytes = Vec::new();
        write_stream(&mut bytes, prefix, 3, |start, end| {
            Ok((keys[start..end].to_vec(), values[start..end].to_vec()))
        })
        .unwrap();
        assert_eq!(bytes.len() as u64, expected_len(3).unwrap());
        let mut recovered = Vec::new();
        read_stream(
            &mut Cursor::new(&bytes),
            prefix,
            3,
            |_, _, found_keys, found_values| {
                recovered.extend(found_keys.iter().copied().zip(found_values.iter().copied()));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(recovered, keys.into_iter().zip(values).collect::<Vec<_>>());

        let mut damaged = bytes.clone();
        damaged[HEADER_LEN + ROW_BYTES + 4] ^= 1;
        assert!(read_stream(&mut Cursor::new(&damaged), prefix, 3, |_, _, _, _| Ok(())).is_err());
        assert!(read_stream(
            &mut Cursor::new(&bytes),
            header([43u8; 32], 2, 3, 4),
            3,
            |_, _, _, _| Ok(())
        )
        .is_err());
        assert!(read_stream(
            &mut Cursor::new(&bytes[..bytes.len() - 1]),
            prefix,
            3,
            |_, _, _, _| Ok(())
        )
        .is_err());
        let mut extended = bytes;
        extended.push(0);
        assert!(read_stream(&mut Cursor::new(&extended), prefix, 3, |_, _, _, _| Ok(())).is_err());
    }
}
