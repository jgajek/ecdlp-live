//! Versioned, integrity-checked public generator tables. A cache is only an
//! acceleration hint: every loaded table is sampled on the original curve and
//! every resulting logarithm is checked there before a proof is signed.
use super::*;
use std::{fs::OpenOptions, io::Read, path::PathBuf};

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

#[derive(Clone, Copy)]
struct IdentityGeometry {
    goal: u32,
    slots: u32,
    dp: u32,
    value_words: u32,
}

fn identity_for_source(
    reference: &Reference,
    geometry: IdentityGeometry,
    id: CurveId,
    jumps: &[Walk],
    source: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"ecdlp-live/public-generator-table/v3\0");
    hasher.update(id.as_str().as_bytes());
    hasher.update([0]);
    hasher.update(SEED.to_le_bytes());
    hasher.update(geometry.goal.to_le_bytes());
    hasher.update(geometry.slots.to_le_bytes());
    hasher.update(geometry.dp.to_le_bytes());
    hasher.update(geometry.value_words.to_le_bytes());
    // Only code that can determine a precomputed table row belongs here.
    // BSGS and L2 kernels compile in a separate CUDA module, so changing
    // their independent walks cannot invalidate a public-generator table.
    hasher.update(source.as_bytes());
    let p = reference.params;
    for value in [p.p, p.n, p.one, p.curve_a, p.r2] {
        feed_u(&mut hasher, value);
    }
    hasher.update(p.n0.to_le_bytes());
    for value in [
        &reference.c.p,
        &reference.c.a,
        &reference.c.b,
        &reference.c.n,
        &reference.c.gx,
        &reference.c.gy,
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

fn identity(engine: &Prepared, id: CurveId, jumps: &[Walk]) -> [u8; 32] {
    identity_for_source(
        &engine.reference,
        IdentityGeometry {
            goal: engine.goal,
            slots: engine.slots,
            dp: engine.dp,
            value_words: engine.value_words,
        },
        id,
        jumps,
        SOURCE_PRECOMP,
    )
}

fn v90_identity(engine: &Prepared, id: CurveId, jumps: &[Walk], windows_lines: bool) -> [u8; 32] {
    identity_for_source(
        &engine.reference,
        IdentityGeometry {
            goal: engine.goal,
            slots: engine.slots,
            dp: engine.dp,
            value_words: engine.value_words,
        },
        id,
        jumps,
        &v90_source(windows_lines),
    )
}

fn v99_identity(engine: &Prepared, id: CurveId, jumps: &[Walk], windows_lines: bool) -> [u8; 32] {
    identity_for_source(
        &engine.reference,
        IdentityGeometry {
            goal: engine.goal,
            slots: engine.slots,
            dp: engine.dp,
            value_words: engine.value_words,
        },
        id,
        jumps,
        &v99_source(windows_lines),
    )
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

fn compatible_identity(
    actual: [u8; HEADER_LEN],
    candidates: &[[u8; 32]],
    goal: u32,
    slots: u32,
    dp: u32,
) -> Result<[u8; 32]> {
    candidates
        .iter()
        .copied()
        .find(|candidate| actual == header(*candidate, goal, slots, dp))
        .ok_or_else(|| "precomputed cache identity, curve or geometry does not match".into())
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

fn load_with_identity(engine: &mut Prepared, path: &Path, cache_identity: [u8; 32]) -> Result<()> {
    let file = File::open(path)?;
    if file.metadata()?.len() != expected_len(engine.slots, engine.value_words)? {
        return Err("precomputed cache has the wrong byte length".into());
    }
    let mut reader = BufReader::new(file);
    let wanted = header(cache_identity, engine.goal, engine.slots, engine.dp);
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

pub(super) fn load(engine: &mut Prepared, path: &Path, id: CurveId, jumps: &[Walk]) -> Result<()> {
    let mut file = File::open(path)?;
    if file.metadata()?.len() != expected_len(engine.slots, engine.value_words)? {
        return Err("precomputed cache has the wrong byte length".into());
    }
    let mut actual = [0u8; HEADER_LEN];
    file.read_exact(&mut actual)?;
    let candidates = [
        identity(engine, id, jumps),
        v90_identity(engine, id, jumps, false),
        v90_identity(engine, id, jumps, true),
        v99_identity(engine, id, jumps, false),
        v99_identity(engine, id, jumps, true),
    ];
    let selected = compatible_identity(actual, &candidates, engine.goal, engine.slots, engine.dp)?;
    load_with_identity(engine, path, selected)
}

// A completed table keeps the v3 format above. During a long build, two
// independent table/state pairs alternate. The state file is published last,
// so a crash while writing the next pair leaves the previous pair usable.
const PROGRESS_MAGIC: &[u8; 8] = b"ECDLPPB1";
const PROGRESS_HEADER_LEN: usize = 8 + 32 + 4 + 4 + 8;
const PROGRESS_WORDS_PER_THREAD: usize = BATCH * 12;

fn progress_paths(path: &Path, slot: u8) -> (PathBuf, PathBuf) {
    (
        crate::runtime::sidecar(path, &format!(".building-{slot}.table")),
        crate::runtime::sidecar(path, &format!(".building-{slot}.state")),
    )
}

fn progress_header(
    identity: [u8; 32],
    count: u32,
    threads: u32,
    words: usize,
) -> Result<[u8; PROGRESS_HEADER_LEN]> {
    let mut header = [0u8; PROGRESS_HEADER_LEN];
    header[..8].copy_from_slice(PROGRESS_MAGIC);
    header[8..40].copy_from_slice(&identity);
    header[40..44].copy_from_slice(&count.to_le_bytes());
    header[44..48].copy_from_slice(&threads.to_le_bytes());
    header[48..56].copy_from_slice(&u64::try_from(words)?.to_le_bytes());
    Ok(header)
}

fn write_progress(
    writer: &mut impl Write,
    identity: [u8; 32],
    count: u32,
    threads: u32,
    words: &[u32],
) -> Result<()> {
    let expected = (threads as usize)
        .checked_mul(PROGRESS_WORDS_PER_THREAD)
        .ok_or("precomputation progress state length overflow")?;
    if words.len() != expected {
        return Err("precomputation progress state has the wrong length".into());
    }
    let header = progress_header(identity, count, threads, words.len())?;
    let mut hasher = Sha256::new();
    writer.write_all(&header)?;
    hasher.update(header);
    for chunk in words.chunks(1 << 20) {
        let mut bytes = Vec::with_capacity(chunk.len() * 4);
        for word in chunk {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        writer.write_all(&bytes)?;
        hasher.update(bytes);
    }
    writer.write_all(&hasher.finalize())?;
    Ok(())
}

fn read_progress(
    reader: &mut impl Read,
    identity: [u8; 32],
    threads: u32,
) -> Result<(u32, Vec<u32>)> {
    let expected_words = (threads as usize)
        .checked_mul(PROGRESS_WORDS_PER_THREAD)
        .ok_or("precomputation progress state length overflow")?;
    let mut header = [0u8; PROGRESS_HEADER_LEN];
    reader.read_exact(&mut header)?;
    if &header[..8] != PROGRESS_MAGIC
        || header[8..40] != identity
        || u32::from_le_bytes(header[44..48].try_into()?) != threads
        || u64::from_le_bytes(header[48..56].try_into()?) != expected_words as u64
    {
        return Err("precomputation progress identity or geometry does not match".into());
    }
    let count = u32::from_le_bytes(header[40..44].try_into()?);
    let mut hasher = Sha256::new();
    hasher.update(header);
    let mut words = Vec::with_capacity(expected_words);
    for start in (0..expected_words).step_by(1 << 20) {
        let len = ((1 << 20).min(expected_words - start)) * 4;
        let mut bytes = vec![0u8; len];
        reader.read_exact(&mut bytes)?;
        hasher.update(&bytes);
        words.extend(
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|part| u32::from_le_bytes(*part)),
        );
    }
    let mut digest = [0u8; 32];
    reader.read_exact(&mut digest)?;
    if digest.as_slice() != hasher.finalize().as_slice() {
        return Err("precomputation progress checksum mismatch".into());
    }
    let mut extra = [0u8; 1];
    if reader.read(&mut extra)? != 0 {
        return Err("precomputation progress has trailing data".into());
    }
    Ok((count, words))
}

fn read_progress_file(path: &Path, identity: [u8; 32], threads: u32) -> Result<(u32, Vec<u32>)> {
    let expected_words = (threads as usize)
        .checked_mul(PROGRESS_WORDS_PER_THREAD)
        .ok_or("precomputation progress state length overflow")?;
    let expected_bytes = PROGRESS_HEADER_LEN as u64 + (expected_words as u64) * 4 + 32;
    let file = File::open(path)?;
    if file.metadata()?.len() != expected_bytes {
        return Err("precomputation progress has the wrong byte length".into());
    }
    read_progress(&mut BufReader::new(file), identity, threads)
}

pub(super) fn load_partial(
    engine: &mut Prepared,
    path: &Path,
    id: CurveId,
    jumps: &[Walk],
) -> Result<Option<u32>> {
    let identities = [
        identity(engine, id, jumps),
        v90_identity(engine, id, jumps, false),
        v90_identity(engine, id, jumps, true),
        v99_identity(engine, id, jumps, false),
        v99_identity(engine, id, jumps, true),
    ];
    let mut candidates = Vec::new();
    let mut saw_progress = false;
    for slot in 0..2u8 {
        let (table, state) = progress_paths(path, slot);
        if !table.exists() && !state.exists() {
            continue;
        }
        saw_progress |= state.exists();
        if !table.exists() || !state.exists() {
            continue;
        }
        for cache_identity in identities {
            if let Ok((count, words)) = read_progress_file(&state, cache_identity, engine.threads) {
                if count < engine.goal {
                    candidates.push((count, slot, table.clone(), words, cache_identity));
                }
                break;
            }
        }
    }
    candidates.sort_by_key(|(count, ..)| std::cmp::Reverse(*count));
    for (count, slot, table, words, cache_identity) in candidates {
        // The state and table must bind to the same exact source identity.
        // A mismatched pair cannot be combined, even if each is separately
        // valid under a different compatible kernel version.
        if load_with_identity(engine, &table, cache_identity).is_err() {
            continue;
        }
        engine
            .device
            .stream
            .memcpy_htod(&words, &mut engine.states)?;
        engine
            .device
            .stream
            .memcpy_htod(&[count], &mut engine.count)?;
        engine.device.stream.synchronize()?;
        engine.partial_slot = Some(slot);
        return Ok(Some(count));
    }
    if saw_progress {
        Err("no valid partial public table remains; leaving checkpoint files intact".into())
    } else {
        Ok(None)
    }
}

pub(super) fn save_partial(
    engine: &mut Prepared,
    path: &Path,
    id: CurveId,
    jumps: &[Walk],
) -> Result<u32> {
    let count = engine.device.stream.clone_dtoh(&engine.count)?[0];
    if count >= engine.goal {
        return Err("completed public table must use the final cache format".into());
    }
    let slot = engine.partial_slot.map_or(0, |previous| 1 - previous);
    let (table, state) = progress_paths(path, slot);
    // Remove only the older target slot. The other slot remains a complete,
    // checksummed recovery point throughout this publication.
    if state.exists() {
        fs::remove_file(&state)?;
    }
    if table.exists() {
        fs::remove_file(&table)?;
    }
    save(engine, &table, id, jumps)?;
    let result = (|| -> Result<()> {
        let words = engine.device.stream.clone_dtoh(&engine.states)?;
        let temporary = crate::runtime::sidecar(&state, ".tmp");
        if temporary.exists() {
            fs::remove_file(&temporary)?;
        }
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        let mut writer = BufWriter::new(file);
        write_progress(
            &mut writer,
            identity(engine, id, jumps),
            count,
            engine.threads,
            &words,
        )?;
        writer.flush()?;
        writer.get_ref().sync_all()?;
        drop(writer);
        fs::hard_link(&temporary, &state)?;
        fs::remove_file(&temporary)?;
        crate::runtime::sync_parent(&state)?;
        Ok(())
    })();
    result?;
    engine.partial_slot = Some(slot);
    Ok(count)
}

pub(super) fn discard_partial(path: &Path) -> Result<()> {
    for slot in 0..2u8 {
        let (table, state) = progress_paths(path, slot);
        if state.exists() {
            fs::remove_file(state)?;
        }
        if table.exists() {
            fs::remove_file(table)?;
        }
    }
    Ok(())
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
    fn v90_source_reproduces_saved_workstation_p96_identity() {
        // Exact header bytes from the checksummed 91,658,830-endpoint
        // December 23 workstation state. This ties the archived v0.7.90
        // source to the real partial cache rather than a synthetic fixture.
        let reference = Reference::new(CurveId::Ecdlp96).unwrap();
        let entries = jumps(&reference);
        let geometry = IdentityGeometry {
            goal: 1 << 29,
            slots: 1 << 30,
            dp: 20,
            value_words: 3,
        };
        let old = identity_for_source(
            &reference,
            geometry,
            CurveId::Ecdlp96,
            &entries,
            &v90_source(true),
        );
        assert_eq!(
            hex::encode(old),
            "4ce7d4246db693daa512b5dd13839937c6f7ae07501be57a6ba073c0d74c974b"
        );
        let small = IdentityGeometry {
            goal: 256,
            slots: 512,
            dp: 20,
            value_words: 3,
        };
        assert_eq!(
            hex::encode(identity_for_source(
                &reference,
                small,
                CurveId::Ecdlp96,
                &entries,
                &v90_source(true),
            )),
            "51565cf24fc5d4482f16e7fcffbf1003fb0178b1a3346d19ecca7b3b68b7e5c4"
        );
        let current = identity_for_source(
            &reference,
            geometry,
            CurveId::Ecdlp96,
            &entries,
            SOURCE_PRECOMP,
        );
        assert_ne!(current, old);
        let old_lf = identity_for_source(
            &reference,
            geometry,
            CurveId::Ecdlp96,
            &entries,
            &v90_source(false),
        );
        assert_ne!(old_lf, old);
        let candidates = [current, old_lf, old];
        let archived = header(old, 1 << 29, 1 << 30, 20);
        assert_eq!(
            compatible_identity(archived, &candidates, 1 << 29, 1 << 30, 20).unwrap(),
            old
        );
        assert!(compatible_identity(archived, &candidates, 1 << 29, 1 << 30, 21).is_err());
        let mut damaged = archived;
        damaged[8] ^= 1;
        assert!(compatible_identity(damaged, &candidates, 1 << 29, 1 << 30, 20).is_err());
    }

    #[test]
    fn v99_source_reproduces_complete_workstation_p96_identity() {
        // Header of the v0.7.99 cache that the RTX 4090 verified and loaded
        // with 536,870,912 endpoints on January 2, 2027.
        let reference = Reference::new(CurveId::Ecdlp96).unwrap();
        let entries = jumps(&reference);
        let geometry = IdentityGeometry {
            goal: 1 << 29,
            slots: 1 << 30,
            dp: 20,
            value_words: 3,
        };
        let old = identity_for_source(
            &reference,
            geometry,
            CurveId::Ecdlp96,
            &entries,
            &v99_source(true),
        );
        assert_eq!(
            hex::encode(old),
            "ee7691396ba48d6c9725c4d3b804beec0a139eb09f14192656334f427adafdad"
        );
        let candidates = [
            identity_for_source(
                &reference,
                geometry,
                CurveId::Ecdlp96,
                &entries,
                SOURCE_PRECOMP,
            ),
            identity_for_source(
                &reference,
                geometry,
                CurveId::Ecdlp96,
                &entries,
                &v99_source(false),
            ),
            old,
        ];
        let archived = header(old, 1 << 29, 1 << 30, 20);
        assert_eq!(
            compatible_identity(archived, &candidates, 1 << 29, 1 << 30, 20).unwrap(),
            old
        );
        assert!(compatible_identity(archived, &candidates, 1 << 29, 1 << 30, 21).is_err());
    }

    #[test]
    fn released_v90_p96_table_replays_every_public_row() {
        let bytes = include_bytes!("../compat/v0_7_90/p96-small.bin");
        assert_eq!(
            hex::encode(Sha256::digest(bytes)),
            "7fb0bcd3fccbfed2876582c890b8f2df59880ca06c64928bdbba97cbd022629a"
        );
        let reference = Reference::new(CurveId::Ecdlp96).unwrap();
        let generator = reference.group.generator();
        let entries = jumps(&reference);
        let old = identity_for_source(
            &reference,
            IdentityGeometry {
                goal: 256,
                slots: 512,
                dp: 20,
                value_words: 3,
            },
            CurveId::Ecdlp96,
            &entries,
            &v90_source(true),
        );
        let mut occupied = 0;
        read_stream(
            &mut Cursor::new(bytes),
            header(old, 256, 512, 20),
            512,
            3,
            |_, _, keys, values| {
                for (&key, &value) in keys.iter().zip(values) {
                    if key == u32::MAX {
                        continue;
                    }
                    let scalar = integer(value);
                    if scalar >= reference.c.n {
                        return Err("legacy table scalar outside subgroup".into());
                    }
                    let point = reference.group.scale(&generator, &scalar);
                    let walk = reference.encode(point, scalar, BigUint::zero());
                    if walk.x.0[0] & ((1 << 20) - 1) != 0 || fingerprint(point_hash(walk)) != key {
                        return Err("legacy table row differs from original curve".into());
                    }
                    occupied += 1;
                }
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(occupied, 256);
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

    #[test]
    fn progress_state_round_trips_and_rejects_damage_or_wrong_geometry() {
        let words: Vec<u32> = (0..2 * PROGRESS_WORDS_PER_THREAD as u32).collect();
        let mut bytes = Vec::new();
        write_progress(&mut bytes, [7; 32], 123, 2, &words).unwrap();
        assert_eq!(
            read_progress(&mut Cursor::new(&bytes), [7; 32], 2).unwrap(),
            (123, words.clone())
        );
        assert!(read_progress(&mut Cursor::new(&bytes), [8; 32], 2).is_err());
        assert!(read_progress(&mut Cursor::new(&bytes), [7; 32], 3).is_err());
        let mut damaged = bytes.clone();
        damaged[PROGRESS_HEADER_LEN + 7] ^= 1;
        assert!(read_progress(&mut Cursor::new(&damaged), [7; 32], 2).is_err());
        assert!(read_progress(&mut Cursor::new(&bytes[..bytes.len() - 1]), [7; 32], 2).is_err());
        let mut extended = bytes;
        extended.push(0);
        assert!(read_progress(&mut Cursor::new(&extended), [7; 32], 2).is_err());
        assert!(write_progress(&mut Vec::new(), [7; 32], 123, 2, &words[..1]).is_err());
    }
}
