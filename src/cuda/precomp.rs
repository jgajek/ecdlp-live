//! Experimental fixed-generator DP preprocessing; every hit is CPU-verified.
use super::*;
mod cache;

const SOURCE_PRECOMP: &str = concat!(
    include_str!("../cuda_kernel.cu"),
    "\n",
    include_str!("shared_kernel_helpers.cu"),
    "\n",
    include_str!("precomp_kernel.cu")
);

// Older cache identities hashed include_str! bytes, which were CRLF on Windows
// and LF on Linux; the explicit separators were LF on both. Rebuild both exact
// source variants from pinned Git blobs before accepting an older cache.
fn legacy_source(kernel: &str, helpers: &str, precomp: &str, windows_lines: bool) -> String {
    fn lines(source: &str, windows_lines: bool) -> String {
        let normalized = source.replace("\r\n", "\n");
        if windows_lines {
            normalized.replace('\n', "\r\n")
        } else {
            normalized
        }
    }
    format!(
        "{}\n{}\n{}",
        lines(kernel, windows_lines),
        lines(helpers, windows_lines),
        lines(precomp, windows_lines)
    )
}

fn v90_source(windows_lines: bool) -> String {
    legacy_source(
        include_str!("compat/v0_7_90/cuda_kernel.cu"),
        include_str!("compat/v0_7_90/shared_kernel_helpers.cu"),
        include_str!("compat/v0_7_90/precomp_kernel.cu"),
        windows_lines,
    )
}

fn v99_source(windows_lines: bool) -> String {
    legacy_source(
        include_str!("compat/v0_7_99/cuda_kernel.cu"),
        include_str!("compat/v0_7_99/shared_kernel_helpers.cu"),
        include_str!("compat/v0_7_99/precomp_kernel.cu"),
        windows_lines,
    )
}

pub(super) fn kernels() -> Result<Arc<Ptx>> {
    static PTX: OnceLock<resident::Resident<Ptx>> = OnceLock::new();
    PTX.get_or_init(|| resident::Resident::new(1)).get(0, || {
        Ok(compile_ptx_with_opts(
            SOURCE_PRECOMP,
            CompileOptions {
                arch: Some("compute_75"),
                options: vec!["--std=c++14".into()],
                ..Default::default()
            },
        )?)
    })
}

/// The P96 reducer changes arithmetic only; public walks and cache identity
/// remain byte-for-byte compatible with the generic kernel.
pub(super) fn p96_kernels() -> Result<Arc<Ptx>> {
    static PTX: OnceLock<resident::Resident<Ptx>> = OnceLock::new();
    PTX.get_or_init(|| resident::Resident::new(1)).get(0, || {
        Ok(compile_ptx_with_opts(
            SOURCE_PRECOMP,
            CompileOptions {
                arch: Some("compute_75"),
                options: vec!["--std=c++14".into(), "-DECDLP96_SPECIAL=1".into()],
                ..Default::default()
            },
        )?)
    })
}

fn block_inv_source() -> Result<String> {
    let kernel = include_str!("precomp_kernel.cu");
    const CALL: &str = "U inverse=inv(product,c);";
    if kernel.matches(CALL).count() != 1 {
        return Err("public-table inversion call changed; review the cooperative variant".into());
    }
    Ok(format!(
        "{}\n{}\n{}\n{}",
        include_str!("../cuda_kernel.cu"),
        include_str!("shared_kernel_helpers.cu"),
        include_str!("precomp_block_inverse.cu"),
        kernel.replacen(CALL, "U inverse=precomp_block_inverse(product,c);", 1)
    ))
}

pub(super) fn block_inv_kernels(p96_special: bool) -> Result<Arc<Ptx>> {
    static PTX: OnceLock<resident::Resident<Ptx>> = OnceLock::new();
    PTX.get_or_init(|| resident::Resident::new(2))
        .get(usize::from(p96_special), || {
            let mut options = vec!["--std=c++14".into()];
            if p96_special {
                options.push("-DECDLP96_SPECIAL=1".into());
            }
            Ok(compile_ptx_with_opts(
                &block_inv_source()?,
                CompileOptions {
                    arch: Some("compute_75"),
                    options,
                    ..Default::default()
                },
            )?)
        })
}

const SEED: u64 = 0xecd1_6400;

#[derive(clap::Args)]
pub(crate) struct Args {
    #[arg(long, default_value="ecdlp-64", value_parser=crate::parse_curve)]
    curve: String,
    #[arg(long, value_parser=crate::parse_handle)]
    handle: String,
    #[arg(long)]
    date: Option<String>,
    #[arg(long)]
    beacon: Option<std::path::PathBuf>,
    #[arg(long,num_args=1..,requires="out_dir",conflicts_with_all=["date","beacon","out"])]
    beacon_series: Vec<std::path::PathBuf>,
    #[arg(long)]
    out: Option<std::path::PathBuf>,
    #[arg(long, requires = "beacon_series", conflicts_with = "out")]
    out_dir: Option<std::path::PathBuf>,
    /// At 50% fill, store 2^table-bits public endpoints; default 29 for ECDLP-80/96
    #[arg(long,value_parser=clap::value_parser!(u32).range(8..=29))]
    table_bits: Option<u32>,
    /// Occupancy of the public hash table (50% preserves existing caches)
    #[arg(long, default_value_t = 50, value_parser=clap::value_parser!(u32).range(50..=75))]
    table_fill_percent: u32,
    #[arg(long,value_parser=clap::value_parser!(u32).range(1..=24))]
    dp_bits: Option<u32>,
    #[arg(long, default_value_t = 0)]
    device: usize,
    #[arg(long,default_value_t=32768,value_parser=clap::value_parser!(u32).range(128..=131072))]
    gpu_threads: u32,
    /// Public-table preparation budget (ECDLP-96 default 86400 s; ECDLP-80 1800 s; others 300 s)
    #[arg(long,value_parser=clap::value_parser!(u64).range(1..=86400))]
    build_seconds: Option<u64>,
    /// Per-target online search budget (ECDLP-80 default 1800 s; other curves 5 s)
    #[arg(long,value_parser=clap::value_parser!(u64).range(1..=86400))]
    max_seconds: Option<u64>,
    /// Reuse a verified public generator table, or build and save one if absent
    #[arg(long)]
    table_cache: Option<std::path::PathBuf>,
}

#[derive(clap::Args)]
pub(crate) struct PrepareArgs {
    #[arg(long, default_value="ecdlp-80", value_parser=crate::parse_curve)]
    curve: String,
    /// Existing verified table to reload, or new path for a public table
    #[arg(long)]
    table_cache: std::path::PathBuf,
    #[arg(long,value_parser=clap::value_parser!(u32).range(8..=29))]
    table_bits: Option<u32>,
    /// Occupancy of the public hash table (50% preserves existing caches)
    #[arg(long, default_value_t = 50, value_parser=clap::value_parser!(u32).range(50..=75))]
    table_fill_percent: u32,
    #[arg(long,value_parser=clap::value_parser!(u32).range(1..=24))]
    dp_bits: Option<u32>,
    #[arg(long, default_value_t = 0)]
    device: usize,
    #[arg(long,default_value_t=32768,value_parser=clap::value_parser!(u32).range(128..=131072))]
    gpu_threads: u32,
    #[arg(long,value_parser=clap::value_parser!(u64).range(1..=86400))]
    build_seconds: Option<u64>,
}

fn build_budget(id: CurveId, requested: Option<u64>) -> Duration {
    Duration::from_secs(requested.unwrap_or(match id {
        CurveId::Ecdlp96 => 86400,
        CurveId::Ecdlp80 => 1800,
        _ => 300,
    }))
}

pub(crate) fn supported(id: CurveId) -> bool {
    crate::walk96::precomputed_supported(id)
}
#[derive(Clone, Copy)]
pub(crate) struct TableGeometry {
    pub(crate) bits: Option<u32>,
    pub(crate) dp: Option<u32>,
    pub(crate) fill_percent: u32,
}
fn limits(
    id: CurveId,
    bits: Option<u32>,
    dp: Option<u32>,
    fill_percent: u32,
) -> Result<(u32, u32, u32)> {
    if !supported(id) {
        return Err(
            "fixed-generator GPU preprocessing supports ecdlp-36/52/64/80/96 and ss-36/52/68"
                .into(),
        );
    }
    let (default_bits, default_dp) =
        match id {
            CurveId::Ecdlp36 | CurveId::Ss36 => (12, 4),
            CurveId::Ecdlp52 | CurveId::Ss52 => (24, 5),
            CurveId::Ecdlp64 => (27, 9),
            CurveId::Ecdlp80 => (29, 12),
            CurveId::Ecdlp96 => (29, 20),
            CurveId::Ss68 => (26, 8),
            _ => return Err(
                "fixed-generator GPU preprocessing supports ecdlp-36/52/64/80/96 and ss-36/52/68"
                    .into(),
            ),
        };
    let bits = bits.unwrap_or(default_bits);
    let dp = dp.unwrap_or(default_dp);
    let r = Reference::new(id)?;
    if !(8..=29).contains(&bits)
        || !(1..=24).contains(&dp)
        || !(50..=75).contains(&fill_percent)
        || u64::from(bits + dp + 4) >= r.c.n.bits()
        || r.c.p.bits() > 96
        || r.c.n.bits() > 96
    {
        return Err("invalid preprocessing size, density or field width".into());
    }
    let slots = 1u32 << (bits + 1);
    let goal = (u64::from(slots) * u64::from(fill_percent) / 100) as u32;
    Ok((goal, slots, dp))
}
fn jumps(r: &Reference) -> Vec<Walk> {
    r.table(&r.group.generator(), SEED)
        .into_iter()
        .map(|mut w| {
            w.a = limbs(&((integer(w.a) + integer(w.b)) % &r.c.n));
            w.b = U::default();
            w
        })
        .collect()
}
fn mix(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58476d1ce4e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
fn point_hash(w: Walk) -> u64 {
    let x = u64::from(w.x.0[0]) | (u64::from(w.x.0[1]) << 32);
    let y = u64::from(w.y.0[0]) | (u64::from(w.y.0[1]) << 32);
    let high = (u64::from(w.x.0[2]) << 32) | u64::from(w.y.0[2]);
    mix(x ^ y.rotate_left(23) ^ high.rotate_left(41))
}
fn fingerprint(hash: u64) -> u32 {
    let key = (hash >> 32) as u32;
    if key == u32::MAX {
        u32::MAX - 1
    } else {
        key
    }
}
fn unpack_value(key: u32, words: &[u32], value_words: u32) -> U {
    if key == u32::MAX {
        return U::default();
    }
    if value_words == 2 {
        U([words[0], words[1], 0])
    } else {
        U([words[0], words[1], words[2]])
    }
}
fn validate_value(key: u32, value: U, value_words: u32) -> Result<()> {
    if value_words == 2 && key != u32::MAX && value.0[2] != 0 {
        return Err("compact precomputed row exceeds its 64-bit scalar bound".into());
    }
    Ok(())
}
fn stored_scalar_words(id: CurveId) -> u32 {
    if matches!(id, CurveId::Ecdlp64 | CurveId::Ss68) {
        2
    } else {
        3
    }
}
fn launch(threads: u32) -> LaunchConfig {
    LaunchConfig {
        grid_dim: (threads.div_ceil(128), 1, 1),
        block_dim: (128, 1, 1),
        shared_mem_bytes: 0,
    }
}

fn recover(r: &Reference, target: &Point, pre: U, online: U) -> Result<Option<BigUint>> {
    let pre = integer(pre);
    let online = integer(online);
    let n = &r.c.n;
    if pre >= *n || online >= *n {
        return Err("precomputed candidate coefficient is out of range".into());
    }
    let scalar = if pre >= online {
        pre - online
    } else {
        n - (online - pre)
    };
    if r.group.scale(&r.group.generator(), &scalar) == *target {
        Ok(Some(scalar))
    } else {
        Ok(None)
    }
}

#[derive(Clone, Copy, Debug)]
struct Candidate {
    pre: U,
    online: U,
    hash: u64,
    slot: u32,
}
impl Candidate {
    fn from_words(words: [u32; 9]) -> Self {
        Self {
            pre: U([words[0], words[1], words[2]]),
            online: U([words[3], words[4], words[5]]),
            hash: u64::from(words[6]) | (u64::from(words[7]) << 32),
            slot: words[8],
        }
    }
}

// Equal fingerprints must all be tried: a false candidate can precede the
// genuine row in the same probe chain. The GPU publishes the first row's
// exact slot and hash, then the CPU verifies each matching coefficient.
fn recover_chain(
    r: &Reference,
    target: &Point,
    candidate: Candidate,
    mask: u32,
    mut row: impl FnMut(usize) -> Result<(u32, U)>,
) -> Result<Option<BigUint>> {
    let slot = candidate.slot as usize;
    if slot > mask as usize {
        return Err("precomputed candidate slot is out of range".into());
    }
    if let Some(d) = recover(r, target, candidate.pre, candidate.online)? {
        return Ok(Some(d));
    }
    let key = fingerprint(candidate.hash);
    for offset in 1..4096usize {
        let next = (slot + offset) & mask as usize;
        let (found_key, a) = row(next)?;
        if found_key == u32::MAX {
            return Ok(None);
        }
        if found_key == key {
            if let Some(d) = recover(r, target, a, candidate.online)? {
                return Ok(Some(d));
            }
        }
    }
    Err("precomputed lookup exceeded its 4096-row probe bound".into())
}

pub(crate) struct Prepared {
    device: Arc<Device>,
    reference: Reference,
    p96_special: bool,
    cache_loaded: bool,
    table_build_seconds: f64,
    partial_slot: Option<u8>,
    threads: u32,
    goal: u32,
    slots: u32,
    value_words: u32,
    dp: u32,
    params: CudaSlice<Params>,
    table: CudaSlice<Walk>,
    seeds: CudaSlice<u32>,
    states: CudaSlice<u32>,
    prefix: CudaSlice<u32>,
    keys: CudaSlice<u32>,
    values: CudaSlice<u32>,
    count: CudaSlice<u32>,
    error: CudaSlice<u32>,
    answer: CudaSlice<u32>,
    build: CudaFunction,
    search: CudaFunction,
    target: CudaFunction,
}
impl Prepared {
    pub(crate) fn new_with_cache(
        id: CurveId,
        index: usize,
        geometry: TableGeometry,
        threads: u32,
        budget: Duration,
        cache_path: Option<&Path>,
    ) -> Result<Self> {
        let (goal, slots, dp) = limits(id, geometry.bits, geometry.dp, geometry.fill_percent)?;
        if !(128..=131072).contains(&threads) || budget.is_zero() {
            return Err("invalid preprocessing execution limits".into());
        }
        if id == CurveId::Ecdlp96 && cache_path.is_none() {
            return Err(
                "ECDLP-96 preprocessing requires --table-cache for durable recovery".into(),
            );
        }
        let _cache_lock = cache_path
            .map(|path| crate::runtime::JobLock::acquire(&crate::runtime::sidecar(path, ".lock")))
            .transpose()?;
        let reference = Reference::new(id)?;
        let value_words = stored_scalar_words(id);
        if value_words == 2 && reference.c.n.bits() > 64 {
            return Err("compact precomputed table exceeds its 64-bit scalar bound".into());
        }
        let p96_special =
            id == CurveId::Ecdlp96 && std::env::var("ECDLP_CUDA_P96_SPECIAL").as_deref() == Ok("1");
        let block_inv = std::env::var("ECDLP_CUDA_PRECOMP_BLOCK_INV").as_deref() == Ok("1");
        if block_inv && !threads.is_multiple_of(128) {
            return Err(
                "cooperative public-table inversion requires GPU threads divisible by 128".into(),
            );
        }
        if p96_special && reference.params.p != U([0xffff_ffef, u32::MAX, u32::MAX]) {
            return Err("P96 specialized CUDA arithmetic requires p=2^96-17".into());
        }
        let device = Device::new_variant(index, p96_special)?;
        device.check(&reference, &reference.group.generator())?;
        device.stream.synchronize()?;
        if p96_special {
            eprintln!("Using opt-in P96 arithmetic for the public generator table");
        }
        if block_inv {
            eprintln!(
                "Using opt-in four-lane cooperative inversion for the public generator table"
            );
        }
        let required = (slots as usize)
            .checked_mul(4 + value_words as usize * 4)
            .and_then(|n| n.checked_add(threads as usize * BATCH * 108 + 4096))
            .ok_or("preprocessing memory size overflow")?;
        let (free, _) = device.context.mem_get_info()?;
        if required > free.saturating_sub(64 << 20) {
            return Err(format!(
                "preprocessing needs {required} GPU bytes, but only {free} are available"
            )
            .into());
        }
        let precomp_ptx = if block_inv {
            block_inv_kernels(p96_special)?
        } else if p96_special {
            p96_kernels()?
        } else {
            kernels()?
        };
        let module = device.context.load_module((*precomp_ptx).clone())?;
        let clear = module.load_function("precomp_clear")?;
        let build = module.load_function("precomp_build")?;
        let search = module.load_function("precomp_search")?;
        let target = module.load_function("precomp_target")?;
        let params = device.stream.clone_htod(&[reference.params])?;
        let entries = jumps(&reference);
        for w in &entries {
            if reference.point(*w)
                != reference
                    .group
                    .scale(&reference.group.generator(), &integer(w.a))
            {
                return Err("public jump coefficient mismatch".into());
            }
        }
        let table = device.stream.clone_htod(&entries)?;
        let identity = reference
            .group
            .scale(&reference.group.generator(), &BigUint::zero());
        // With target=identity the point is aG; its unused b coefficient has no
        // effect. Online initialization restores a and explicitly sets b=1.
        let seeds =
            device.initial_states(&reference, &identity, SEED ^ 0x4090, threads, &params)?;
        let states = device.stream.clone_dtod(&seeds)?;
        let prefix = device
            .stream
            .alloc_zeros::<u32>(threads as usize * BATCH * 3)?;
        let mut keys = device.stream.alloc_zeros::<u32>(slots as usize)?;
        let values = device
            .stream
            .alloc_zeros::<u32>(slots as usize * value_words as usize)?;
        let count = device.stream.alloc_zeros::<u32>(1)?;
        let error = device.stream.alloc_zeros::<u32>(1)?;
        let answer = device.stream.alloc_zeros::<u32>(9)?;
        // SAFETY: one initialized key per slot; capacity is bounded and exact.
        unsafe {
            device
                .stream
                .launch_builder(&clear)
                .arg(&mut keys)
                .arg(&slots)
                .launch(launch(slots))?;
        }
        let mut engine = Self {
            device,
            reference,
            p96_special,
            cache_loaded: false,
            table_build_seconds: 0.0,
            partial_slot: None,
            threads,
            goal,
            slots,
            value_words,
            dp,
            params,
            table,
            seeds,
            states,
            prefix,
            keys,
            values,
            count,
            error,
            answer,
            build,
            search,
            target,
        };
        if let Some(path) = cache_path {
            if path.exists() {
                cache::load(&mut engine, path, id, &entries)?;
                eprintln!(
                    "Verified and loaded public generator table from {}",
                    path.display()
                );
                engine.check_samples()?;
                engine.prewarm()?;
                engine.cache_loaded = true;
                if let Err(error) = cache::discard_partial(path) {
                    eprintln!("Verified complete public table, but stale partial checkpoints remain: {error}");
                }
                return Ok(engine);
            }
            if let Some(count) = cache::load_partial(&mut engine, path, id, &entries)? {
                eprintln!(
                    "Recovered partial public generator table: {count}/{goal} endpoints from {}",
                    path.display()
                );
            }
        }
        let started = Instant::now();
        let mut reported = Instant::now();
        let mut checkpointed = Instant::now();
        loop {
            if started.elapsed() >= budget {
                if let Some(path) = cache_path {
                    let count = cache::save_partial(&mut engine, path, id, &entries)?;
                    eprintln!("Saved partial public generator table: {count}/{goal} endpoints");
                }
                return Err(
                    "public preprocessing reached its build budget; no complete table was promoted"
                        .into(),
                );
            }
            let found = engine.advance(true, 16)?;
            if found >= goal {
                break;
            }
            if id == CurveId::Ecdlp96 && checkpointed.elapsed() >= Duration::from_secs(3600) {
                if let Some(path) = cache_path {
                    let count = cache::save_partial(&mut engine, path, id, &entries)?;
                    eprintln!("Saved partial public generator table: {count}/{goal} endpoints");
                    checkpointed = Instant::now();
                }
            }
            if reported.elapsed() >= Duration::from_secs(5) {
                eprintln!("Public generator preprocessing: {found}/{goal} endpoints");
                reported = Instant::now();
            }
        }
        engine.table_build_seconds = started.elapsed().as_secs_f64();
        engine.check_samples()?;
        engine.prewarm()?;
        if let Some(path) = cache_path {
            if let Err(error) = cache::save(&engine, path, id, &entries) {
                eprintln!(
                    "Public table cache was not saved to {}: {error}; continuing with verified GPU table",
                    path.display()
                );
            } else if engine.partial_slot.is_some() {
                // Retain the last recovery snapshot until the complete cache
                // survives a fresh digest and original-curve row check.
                cache::load(&mut engine, path, id, &entries)?;
                engine.check_samples()?;
                if let Err(error) = cache::discard_partial(path) {
                    eprintln!("Verified complete public table, but old partial checkpoints remain: {error}");
                }
            }
        }
        Ok(engine)
    }
    fn advance(&mut self, building: bool, iterations: u32) -> Result<u32> {
        let kernel = if building { &self.build } else { &self.search };
        let mask = self.slots - 1;
        let dp_mask = (1u32 << self.dp) - 1;
        // SAFETY: threads*8-state SoA and prefix storage, a 64-entry jump table,
        // two bounded-fill hash arrays, curve-specific value stride, counters and
        // a nine-u32 answer match the ABI.
        // Search uses the table read-only; construction is complete before it.
        unsafe {
            self.device
                .stream
                .launch_builder(kernel)
                .arg(&mut self.states)
                .arg(&mut self.prefix)
                .arg(&self.table)
                .arg(&self.params)
                .arg(&mut self.keys)
                .arg(&mut self.values)
                .arg(&mask)
                .arg(&self.value_words)
                .arg(&mut self.count)
                .arg(&self.goal)
                .arg(&mut self.error)
                .arg(&mut self.answer)
                .arg(&self.threads)
                .arg(&iterations)
                .arg(&dp_mask)
                .launch(launch(self.threads))?;
        }
        let code = self.device.stream.clone_dtoh(&self.error)?[0];
        if code != 0 {
            return Err(format!(
                "precomputed GPU table failed: error {code} (probe or scalar bound)"
            )
            .into());
        }
        Ok(self.device.stream.clone_dtoh(&self.count)?[0])
    }
    fn check_samples(&self) -> Result<()> {
        let mut checked = Vec::new();
        let mut wide_coefficient_seen = false;
        let mask = self.slots - 1;
        for i in 0..1024u64 {
            let slot = (mix(i ^ SEED) as u32 & mask) as usize;
            if checked.contains(&slot) {
                continue;
            }
            let key = self
                .device
                .stream
                .clone_dtoh(&self.keys.slice(slot..slot + 1))?[0];
            if key == u32::MAX {
                continue;
            }
            let words =
                self.device.stream.clone_dtoh(&self.values.slice(
                    slot * self.value_words as usize..(slot + 1) * self.value_words as usize,
                ))?;
            let a = unpack_value(key, &words, self.value_words);
            if integer(a) >= self.reference.c.n {
                return Err("precomputed scalar is out of range".into());
            }
            wide_coefficient_seen |= a.0[2] != 0;
            let point = self
                .reference
                .group
                .scale(&self.reference.group.generator(), &integer(a));
            let w = self.reference.encode(point, integer(a), BigUint::zero());
            if w.x == U::default() && w.y == U::default()
                || w.x.0[0] & ((1u32 << self.dp) - 1) != 0
                || fingerprint(point_hash(w)) != key
            {
                return Err(
                    "precomputed row failed CPU generator/DP/fingerprint verification".into(),
                );
            }
            checked.push(slot);
            if checked.len() == 64 {
                if self.reference.c.n.bits() > 64 && !wide_coefficient_seen {
                    return Err("wide precomputed coefficients were not exercised".into());
                }
                return Ok(());
            }
        }
        Err("not enough distinct valid preprocessing samples".into())
    }
    pub(crate) fn solve(&mut self, target: &Point, budget: Duration) -> Result<BigUint> {
        self.reference.group.validate(target)?;
        if budget.is_zero() {
            return Err("zero precomputed search budget".into());
        }
        let q = self
            .reference
            .encode(target.clone(), BigUint::zero(), BigUint::zero());
        self.device.stream.memcpy_htod(&[0u32], &mut self.count)?;
        self.device.stream.memcpy_htod(&[0u32], &mut self.error)?;
        // SAFETY: immutable public seeds and distinct invocation scratch have
        // identical SoA dimensions. Every target resets all eight states/lane.
        unsafe {
            self.device
                .stream
                .launch_builder(&self.target)
                .arg(&self.seeds)
                .arg(&mut self.states)
                .arg(&self.params)
                .arg(&q)
                .arg(&self.threads)
                .launch(launch(self.threads))?;
        }
        let started = Instant::now();
        let mut rejected = 0;
        while started.elapsed() < budget {
            let found = self.advance(false, 16)?;
            if found == 0 {
                continue;
            }
            if found != 1 {
                return Err("invalid precomputed candidate publication flag".into());
            }
            let words = self.device.stream.clone_dtoh(&self.answer)?;
            let words: [u32; 9] = words
                .try_into()
                .map_err(|_| "invalid precomputed answer size")?;
            let candidate = Candidate::from_words(words);
            let found =
                recover_chain(&self.reference, target, candidate, self.slots - 1, |slot| {
                    let found_key = self
                        .device
                        .stream
                        .clone_dtoh(&self.keys.slice(slot..slot + 1))?[0];
                    let a = if found_key == fingerprint(candidate.hash) {
                        let words = self.device.stream.clone_dtoh(&self.values.slice(
                            slot * self.value_words as usize
                                ..(slot + 1) * self.value_words as usize,
                        ))?;
                        unpack_value(found_key, &words, self.value_words)
                    } else {
                        U::default()
                    };
                    Ok((found_key, a))
                })?;
            if let Some(scalar) = found {
                return Ok(scalar);
            }
            rejected += 1;
            if rejected > 64 {
                return Err(
                    "too many false precomputed candidates; table remains untrusted".into(),
                );
            }
            self.device.stream.memcpy_htod(&[0u32], &mut self.count)?;
        }
        Err("precomputed walk reached its search budget without an original-group solution".into())
    }
    pub(crate) fn prewarm(&mut self) -> Result<()> {
        let g = self.reference.group.generator();
        if self.reference.c.n.bits() > 64 {
            // An 80-bit target can need minutes even with a prepared table.
            // Exercise the target and search kernels without requiring a
            // second complete logarithm before the signed target arrives.
            let q = self.reference.encode(g, BigUint::zero(), BigUint::zero());
            unsafe {
                self.device
                    .stream
                    .launch_builder(&self.target)
                    .arg(&self.seeds)
                    .arg(&mut self.states)
                    .arg(&self.params)
                    .arg(&q)
                    .arg(&self.threads)
                    .launch(launch(self.threads))?;
            }
            self.advance(false, 1)?;
            return Ok(());
        }
        if self.solve(&g, Duration::from_secs(5))? != BigUint::one() {
            return Err("precomputed public generator self-check failed".into());
        }
        Ok(())
    }
    pub(crate) fn threads(&self) -> usize {
        self.threads as usize
    }
}

pub(crate) fn run(args: Args) -> Result<()> {
    use crate::{protocol::*, runtime, Proof, ENGINE_REVISION, SCHEMA};
    use ecdlp_core::{
        curves::canonical_message, keygen::derive_public_key, verify::sign_with_scalar,
    };
    let id = CurveId::from_str(&args.curve).ok_or("invalid curve")?;
    let _limits = limits(id, args.table_bits, args.dp_bits, args.table_fill_percent)?;
    if id == CurveId::Ecdlp96 && !args.table_cache.as_ref().is_some_and(|path| path.is_file()) {
        return Err(
            "ECDLP-96 target search needs a completed --table-cache; run cuda-prepare-table first"
                .into(),
        );
    }
    let series = !args.beacon_series.is_empty();
    let expected = if series {
        None
    } else {
        Some(daily_round(args.date.as_deref())?)
    };
    let inputs: Vec<Option<&Path>> = if series {
        args.beacon_series
            .iter()
            .map(|p| Some(p.as_path()))
            .collect()
    } else {
        vec![args.beacon.as_deref()]
    };
    if args.out.as_ref().is_some_and(|p| p.exists()) {
        return Err("proof already exists".into());
    }
    let started = Instant::now();
    let mut engine = Prepared::new_with_cache(
        id,
        args.device,
        TableGeometry {
            bits: args.table_bits,
            dp: args.dp_bits,
            fill_percent: args.table_fill_percent,
        },
        args.gpu_threads,
        build_budget(id, args.build_seconds),
        args.table_cache.as_deref(),
    )?;
    crate::prewarm_beacon_verification();
    let preparation_seconds = started.elapsed().as_secs_f64();
    for (i, input) in inputs.into_iter().enumerate() {
        let online = Instant::now();
        let beacon: Beacon = match input {
            Some(path) => serde_json::from_str(&read_bounded(path)?)?,
            None => fetch_beacon(expected.ok_or("missing daily round")?)?,
        };
        if expected.is_some_and(|r| r != beacon.round) {
            return Err("beacon differs from requested daily round".into());
        }
        let round = beacon.round;
        validate_daily_round(round)?;
        verify_beacon(&beacon)?;
        let public_key = derive_public_key(id, round, &randomness_bytes(&beacon.randomness)?)?;
        let path = args.out.clone().unwrap_or_else(|| {
            args.out_dir
                .clone()
                .unwrap_or_else(|| "proofs".into())
                .join(format!(
                    "{}-{round}-precomputed-{}.json",
                    args.curve, args.handle
                ))
        });
        if path.exists() {
            return Err("proof already exists".into());
        }
        let _lock = runtime::JobLock::acquire(&runtime::proof_lock_path(&path))?;
        if path.exists() {
            return Err("proof already exists".into());
        }
        let target = crate::general::Group::for_curve(id).target(&public_key)?;
        let search = Instant::now();
        let scalar = engine.solve(
            &target,
            Duration::from_secs(args.max_seconds.unwrap_or(match id {
                CurveId::Ecdlp96 => 86400,
                CurveId::Ecdlp80 => 1800,
                _ => 5,
            })),
        )?;
        let search_seconds = search.elapsed().as_secs_f64();
        let width = id.spec().sig_bytes;
        let signature = sign_with_scalar(
            id,
            round,
            &args.handle,
            &format!("{:0>width$}", scalar.to_str_radix(16)),
        )?;
        let proof = Proof {
            schema: SCHEMA.into(),
            curve_id: args.curve.clone(),
            handle: args.handle.clone(),
            beacon,
            public_key_compressed: public_key.compressed_hex,
            message: canonical_message(id, round, &args.handle),
            signature_hex: signature,
            compute_ms: online.elapsed().as_millis() as u64,
            total_ops: 0,
            threads: args.gpu_threads as usize,
            engine_revision: format!(
                "{ENGINE_REVISION}+{}",
                if id == CurveId::Ecdlp80 {
                    "cuda-fixed-generator-dp-wide-v2"
                } else {
                    "cuda-fixed-generator-dp-experimental-v1"
                }
            ),
        };
        crate::verify(&proof)?;
        crate::save_new(&path, &proof)?;
        println!(
            "{}",
            serde_json::json!({"curve":id.as_str(),"round":round,"proof":path,"preparation_seconds":preparation_seconds,
            "search_seconds":search_seconds,"online_complete_seconds":online.elapsed().as_secs_f64(),"session_elapsed_seconds":started.elapsed().as_secs_f64(),
            "submitted":false,"experimental":true,"prepared_before_beacon":true,
            "cache_loaded":engine.cache_loaded,"table_reused":i>0 || engine.cache_loaded,
            "p96_special":engine.p96_special,
            "stored_endpoints":engine.goal,"table_slots":engine.slots,
            "table_fill_percent":args.table_fill_percent})
        );
    }
    Ok(())
}

pub(crate) fn prepare(args: PrepareArgs) -> Result<()> {
    let id = CurveId::from_str(&args.curve).ok_or("invalid curve")?;
    limits(id, args.table_bits, args.dp_bits, args.table_fill_percent)?;
    let started = Instant::now();
    let mut engine = Prepared::new_with_cache(
        id,
        args.device,
        TableGeometry {
            bits: args.table_bits,
            dp: args.dp_bits,
            fill_percent: args.table_fill_percent,
        },
        args.gpu_threads,
        build_budget(id, args.build_seconds),
        Some(&args.table_cache),
    )?;
    let cache_loaded = engine.cache_loaded;
    if !cache_loaded {
        // Read the newly published file back through the full identity, digest,
        // geometry and sampled-row checks before reporting preparation success.
        let entries = jumps(&engine.reference);
        cache::load(&mut engine, &args.table_cache, id, &entries)?;
        engine.check_samples()?;
    }
    let bytes = std::fs::metadata(&args.table_cache)?.len();
    println!(
        "{}",
        serde_json::json!({"curve":id.as_str(),"table_cache":args.table_cache,
            "cache_loaded":cache_loaded,"cache_verified":true,"cache_bytes":bytes,
            "p96_special":engine.p96_special,
            "table_build_seconds":engine.table_build_seconds,
            "stored_endpoints":engine.goal,"table_slots":engine.slots,
            "table_fill_percent":args.table_fill_percent,"dp_bits":engine.dp,
            "preparation_seconds":started.elapsed().as_secs_f64()})
    );
    Ok(())
}

#[cfg(test)]
mod tests;
