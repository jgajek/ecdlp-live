//! Versioned, integrity-checked public generator tables. A cache is only an
//! acceleration hint: every loaded table is sampled on the original curve and
//! every resulting logarithm is checked there before a proof is signed.
use super::*;
use std::{fs::OpenOptions, io::Read};

const MAGIC: &[u8; 8] = b"ECDLPTB3";
const HEADER_LEN: usize = 8 + 32 + 4 + 4 + 4;
const CHUNK_ROWS: usize = 1 << 20;
fn row_bytes(value_words: u32) -> Result<usize> {
    if (2..=3).contains(&value_words) {
        Ok(4 + value_words as usize * 4)
    } else {
        Err("invalid precomputed cache scalar width".into())
    }
}

fn feed_u(hasher: &mut Sha256, value: U) {
    for limb in value.0 {
        hasher.update(limb.to_le_bytes());
    }
}

fn identity(engine: &Prepared, id: CurveId, jumps: &[Walk]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"ecdlp-live/public-generator-table/v3\0");
    hasher.update(id.as_str().as_bytes());
    hasher.update([0]);
    hasher.update(SEED.to_le_bytes());
    hasher.update(engine.goal.to_le_bytes());
    hasher.update(engine.slots.to_le_bytes());
    hasher.update(engine.dp.to_le_bytes());
    hasher.update(engine.value_words.to_le_bytes());
    // Only code that can determine a precomputed table row belongs here.
    // BSGS and L2 kernels compile in a separate CUDA module, so changing
    // their independent walks cannot invalidate a public-generator table.
    hasher.update(SOURCE_PRECOMP.as_bytes());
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

fn encode_rows(keys: &[u32], values: &[U], value_words: u32) -> Result<Vec<u8>> {
    if keys.len() != values.len() {
        return Err("precomputed cache row array lengths differ".into());
    }
    let mut bytes = Vec::with_capacity(keys.len() * row_bytes(value_words)?);
    for (key, value) in keys.iter().zip(values) {
        validate_value(*key, *value, value_words)?;
        bytes.extend_from_slice(&key.to_le_bytes());
        for &limb in &value.0[..value_words as usize] {
            bytes.extend_from_slice(&limb.to_le_bytes());
        }
    }
    Ok(bytes)
}

fn decode_rows(bytes: &[u8], value_words: u32) -> Result<(Vec<u32>, Vec<U>)> {
    let width = row_bytes(value_words)?;
    if !bytes.len().is_multiple_of(width) {
        return Err("precomputed cache contains a partial row".into());
    }
    let mut keys = Vec::with_capacity(bytes.len() / width);
    let mut values = Vec::with_capacity(bytes.len() / width);
    for row in bytes.chunks_exact(width) {
        let word = |offset: usize| u32::from_le_bytes(row[offset..offset + 4].try_into().unwrap());
        let key = word(0);
        keys.push(key);
        let value = if value_words == 2 {
            U([word(4), word(8), 0])
        } else {
            U([word(4), word(8), word(12)])
        };
        values.push(if key == u32::MAX { U::default() } else { value });
    }
    Ok((keys, values))
}

fn expected_len(slots: u32, value_words: u32) -> Result<u64> {
    u64::from(slots)
        .checked_mul(row_bytes(value_words)? as u64)
        .and_then(|n| n.checked_add(HEADER_LEN as u64 + 32))
        .ok_or_else(|| "precomputed cache length overflow".into())
}

fn write_stream(
    writer: &mut impl Write,
    prefix: [u8; HEADER_LEN],
    slots: u32,
    value_words: u32,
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
        let rows = encode_rows(&keys, &values, value_words)?;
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
    value_words: u32,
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
        let mut rows = vec![0u8; (end - start) * row_bytes(value_words)?];
        reader.read_exact(&mut rows)?;
        hasher.update(&rows);
        let (keys, values) = decode_rows(&rows, value_words)?;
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
        write_stream(
            &mut writer,
            prefix,
            engine.slots,
            engine.value_words,
            |start, end| {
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
            },
        )?;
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
    if file.metadata()?.len() != expected_len(engine.slots, engine.value_words)? {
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
        engine.value_words,
        |start, end, keys, values| {
            let stride = engine.value_words as usize;
            let mut words = Vec::with_capacity((end - start) * stride);
            for (&key, &value) in keys.iter().zip(values) {
                validate_value(key, value, engine.value_words)?;
                words.extend_from_slice(&value.0[..stride]);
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
        let bytes = encode_rows(&keys, &values, 3).unwrap();
        assert_eq!(bytes.len(), 3 * row_bytes(3).unwrap());
        assert_eq!(
            decode_rows(&bytes, 3).unwrap(),
            (keys.to_vec(), values.to_vec())
        );
        assert!(decode_rows(&bytes[..bytes.len() - 1], 3).is_err());
        let compact_values = [U::default(), U([1, 2, 0]), U([3, 4, 0])];
        let compact = encode_rows(&keys, &compact_values, 2).unwrap();
        assert_eq!(compact.len(), 3 * row_bytes(2).unwrap());
        assert_eq!(
            decode_rows(&compact, 2).unwrap(),
            (keys.to_vec(), compact_values.to_vec())
        );
        assert!(encode_rows(&keys, &values, 2).is_err());
        assert!(decode_rows(&bytes, 4).is_err());
    }

    #[test]
    fn header_binds_geometry_and_length() {
        let identity = [7u8; 32];
        let bytes = header(identity, 1024, 2048, 12);
        assert_eq!(&bytes[..8], MAGIC);
        assert_eq!(&bytes[8..40], &identity);
        assert_ne!(bytes, header(identity, 1024, 2048, 11));
        assert_ne!(bytes, header(identity, 1536, 2048, 12));
        assert_eq!(
            expected_len(2048, 3).unwrap(),
            HEADER_LEN as u64 + 2048 * 16 + 32
        );
        assert_eq!(
            expected_len(2048, 2).unwrap(),
            HEADER_LEN as u64 + 2048 * 12 + 32
        );
    }

    #[test]
    fn streamed_cache_rejects_corruption_and_wrong_identity() {
        let keys = [u32::MAX, 19, 0x7654_3210];
        let values = [U([0, 0, 0]), U([1, 2, 3]), U([4, 5, 0x8000_0001])];
        let prefix = header([42u8; 32], 2, 3, 4);
        let mut bytes = Vec::new();
        write_stream(&mut bytes, prefix, 3, 3, |start, end| {
            Ok((keys[start..end].to_vec(), values[start..end].to_vec()))
        })
        .unwrap();
        assert_eq!(bytes.len() as u64, expected_len(3, 3).unwrap());
        let mut recovered = Vec::new();
        read_stream(
            &mut Cursor::new(&bytes),
            prefix,
            3,
            3,
            |_, _, found_keys, found_values| {
                recovered.extend(found_keys.iter().copied().zip(found_values.iter().copied()));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(recovered, keys.into_iter().zip(values).collect::<Vec<_>>());

        let mut damaged = bytes.clone();
        damaged[HEADER_LEN + row_bytes(3).unwrap() + 4] ^= 1;
        assert!(read_stream(
            &mut Cursor::new(&damaged),
            prefix,
            3,
            3,
            |_, _, _, _| Ok(())
        )
        .is_err());
        assert!(read_stream(
            &mut Cursor::new(&bytes),
            header([43u8; 32], 2, 3, 4),
            3,
            3,
            |_, _, _, _| Ok(())
        )
        .is_err());
        let mut old_format = bytes.clone();
        old_format[..8].copy_from_slice(b"ECDLPTB2");
        assert!(read_stream(
            &mut Cursor::new(&old_format),
            prefix,
            3,
            3,
            |_, _, _, _| Ok(())
        )
        .is_err());
        assert!(read_stream(
            &mut Cursor::new(&bytes[..bytes.len() - 1]),
            prefix,
            3,
            3,
            |_, _, _, _| Ok(())
        )
        .is_err());
        let mut extended = bytes;
        extended.push(0);
        assert!(
            read_stream(&mut Cursor::new(&extended), prefix, 3, 3, |_, _, _, _| Ok(
                ()
            ))
            .is_err()
        );
    }

    #[test]
    fn compact_stream_has_twelve_byte_rows_and_checks_its_checksum() {
        let keys = [u32::MAX, 19, 0x7654_3210];
        let values = [U::default(), U([1, 2, 0]), U([4, 5, 0])];
        let prefix = header([24u8; 32], 2, 3, 4);
        let mut bytes = Vec::new();
        write_stream(&mut bytes, prefix, 3, 2, |start, end| {
            Ok((keys[start..end].to_vec(), values[start..end].to_vec()))
        })
        .unwrap();
        assert_eq!(bytes.len() as u64, expected_len(3, 2).unwrap());
        let mut found = Vec::new();
        read_stream(
            &mut Cursor::new(&bytes),
            prefix,
            3,
            2,
            |_, _, keys, values| {
                found.extend(keys.iter().copied().zip(values.iter().copied()));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(found, keys.into_iter().zip(values).collect::<Vec<_>>());
        let mut damaged = bytes.clone();
        damaged[HEADER_LEN + 5] ^= 1;
        assert!(read_stream(
            &mut Cursor::new(&damaged),
            prefix,
            3,
            2,
            |_, _, _, _| Ok(())
        )
        .is_err());
        assert!(read_stream(&mut Cursor::new(&bytes), prefix, 3, 3, |_, _, _, _| Ok(())).is_err());
    }
}
