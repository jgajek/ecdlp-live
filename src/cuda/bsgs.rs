//! Experimental, memory-bounded fixed-generator BSGS with negation.
//! Tables are process-local and rebuilt before use; no unverified disk cache.
use super::*;
use num_traits::ToPrimitive;

const SOURCE_BSGS: &str = concat!(
    include_str!("../cuda_kernel.cu"),
    "\n",
    include_str!("shared_kernel_helpers.cu"),
    "\n",
    include_str!("bsgs_kernel.cu"),
    "\n",
    include_str!("l2_kernel.cu")
);

#[derive(clap::Args)]
pub(crate) struct Args {
    #[arg(long, value_parser = crate::parse_curve)]
    curve: String,
    #[arg(long, value_parser = crate::parse_handle)]
    handle: String,
    #[arg(long)]
    date: Option<String>,
    #[arg(long)]
    beacon: Option<std::path::PathBuf>,
    /// Signed daily files, solved with one prepared table; requires --out-dir
    #[arg(long, num_args=1.., requires="out_dir", conflicts_with_all=["beacon","date","out"])]
    beacon_series: Vec<std::path::PathBuf>,
    #[arg(long)]
    out: Option<std::path::PathBuf>,
    #[arg(long, requires = "beacon_series", conflicts_with = "out")]
    out_dir: Option<std::path::PathBuf>,
    /// Baby table exponent (default: 17 for 36-bit curves, 27 for 52-bit curves)
    #[arg(long, value_parser=clap::value_parser!(u32).range(8..=28))]
    baby_bits: Option<u32>,
    #[arg(long, default_value_t = 0)]
    device: usize,
    #[arg(long, default_value_t=32768,value_parser=clap::value_parser!(u32).range(128..=131072))]
    gpu_threads: u32,
}

#[derive(Clone, Copy, Debug)]
struct Geometry {
    babies: u32,
    slots: u32,
    stride: u64,
    giants: u32,
    order: u64,
}
impl Geometry {
    fn new(id: CurveId, bits: Option<u32>) -> Result<Self> {
        if !matches!(
            id,
            CurveId::Ecdlp36 | CurveId::Ss36 | CurveId::Ecdlp52 | CurveId::Ss52
        ) {
            return Err("CUDA BSGS currently supports only ECDLP-36/52 and SS-36/52".into());
        }
        let c = ecdlp_core::small_curve::get_small_curve(id).ok_or("missing small curve")?;
        let bits = bits.unwrap_or(if c.bits <= 36 { 17 } else { 27 });
        if !(8..=28).contains(&bits) {
            return Err("baby bits must be in 8..=28".into());
        }
        let babies = 1u32 << bits;
        let stride = 2 * u64::from(babies) + 1;
        if stride >= c.n {
            return Err("baby interval must be shorter than the subgroup order".into());
        }
        let giants = u32::try_from(c.n.div_ceil(stride))
            .map_err(|_| "baby table is too small: giant count exceeds 32 bits")?;
        Ok(Self {
            babies,
            slots: babies * 2,
            stride,
            giants,
            order: c.n,
        })
    }
    fn recover(&self, index: u32, j: u32) -> Result<[u64; 2]> {
        if index >= self.giants || j > self.babies {
            return Err("GPU candidate exceeds BSGS geometry".into());
        }
        let n = u128::from(self.order);
        let base = u128::from(index) * u128::from(self.stride);
        Ok([
            ((base + u128::from(j)) % n) as u64,
            ((base + n - u128::from(j)) % n) as u64,
        ])
    }
}

pub(super) fn kernels() -> Result<Arc<Ptx>> {
    static PTX: OnceLock<resident::Resident<Ptx>> = OnceLock::new();
    PTX.get_or_init(|| resident::Resident::new(1)).get(0, || {
        Ok(compile_ptx_with_opts(
            SOURCE_BSGS,
            CompileOptions {
                arch: Some("compute_75"),
                options: vec!["--std=c++14".into()],
                ..Default::default()
            },
        )?)
    })
}

/// Opt-in p=2^96-17 Montgomery reducer for the existing L2 walk.
pub(super) fn p96_kernels() -> Result<Arc<Ptx>> {
    static PTX: OnceLock<resident::Resident<Ptx>> = OnceLock::new();
    PTX.get_or_init(|| resident::Resident::new(1)).get(0, || {
        Ok(compile_ptx_with_opts(
            SOURCE_BSGS,
            CompileOptions {
                arch: Some("compute_75"),
                options: vec!["--std=c++14".into(), "-DECDLP96_SPECIAL=1".into()],
                ..Default::default()
            },
        )?)
    })
}

/// Experimental 128-thread cooperative inversion for the L2 walk. The
/// arithmetic and walk rule are unchanged; only the inversion schedule differs.
pub(super) fn block_kernels(p96_special: bool) -> Result<Arc<Ptx>> {
    static PTX: OnceLock<resident::Resident<Ptx>> = OnceLock::new();
    PTX.get_or_init(|| resident::Resident::new(2))
        .get(usize::from(p96_special), || {
            let mut options = vec!["--std=c++14".into(), "-DECDLP_BLOCK_INV=1".into()];
            if p96_special {
                options.push("-DECDLP96_SPECIAL=1".into());
            }
            Ok(compile_ptx_with_opts(
                SOURCE_BSGS,
                CompileOptions {
                    arch: Some("compute_75"),
                    options,
                    ..Default::default()
                },
            )?)
        })
}

fn launch_config(elements: u32) -> LaunchConfig {
    LaunchConfig {
        grid_dim: (elements.div_ceil(128), 1, 1),
        block_dim: (128, 1, 1),
        shared_mem_bytes: 0,
    }
}

pub(crate) struct Prepared {
    device: Arc<Device>,
    reference: Reference,
    geometry: Geometry,
    threads: u32,
    params: CudaSlice<Params>,
    keys: CudaSlice<u64>,
    values: CudaSlice<u32>,
    seeds: CudaSlice<Walk>,
    scratch: CudaSlice<Walk>,
    search: CudaFunction,
    delta: Walk,
    last_giants: u64,
}
impl Prepared {
    pub(crate) fn new(id: CurveId, index: usize, bits: Option<u32>, threads: u32) -> Result<Self> {
        let geometry = Geometry::new(id, bits)?;
        if !(128..=131072).contains(&threads) {
            return Err("invalid BSGS GPU thread count".into());
        }
        let reference = Reference::new(id)?;
        if reference.c.p.bits() > 64 || reference.c.n.to_u64() != Some(geometry.order) {
            return Err("BSGS coordinate/order width mismatch".into());
        }
        let device = Device::new(index)?;
        device.check(&reference, &reference.group.generator())?;
        let module = device.context.load_module((*kernels()?).clone())?;
        let clear = module.load_function("bsgs_clear")?;
        let seed = module.load_function("bsgs_seed")?;
        let build = module.load_function("bsgs_build")?;
        let search = module.load_function("bsgs_search")?;
        let params = device.stream.clone_htod(&[reference.params])?;
        let mut keys = device.stream.alloc_zeros::<u64>(geometry.slots as usize)?;
        let mut values = device.stream.alloc_zeros::<u32>(geometry.slots as usize)?;
        let count = threads as usize * BATCH;
        let mut seeds = device.stream.alloc_zeros::<Walk>(count)?;
        let mut scratch = device.stream.alloc_zeros::<Walk>(count)?;
        let mut error = device.stream.alloc_zeros::<u32>(1)?;
        let generator = reference.encode(
            reference.group.generator(),
            BigUint::zero(),
            BigUint::zero(),
        );
        let encode = |scalar: u64| {
            reference.encode(
                reference
                    .group
                    .scale(&reference.group.generator(), &BigUint::from(scalar)),
                BigUint::zero(),
                BigUint::zero(),
            )
        };
        let baby_delta = encode(count as u64 % geometry.order);
        let negative_step =
            (geometry.order - (count as u64 * geometry.stride) % geometry.order) % geometry.order;
        let delta = encode(negative_step);
        // SAFETY: layouts match the unchanged arithmetic source; all buffers are
        // initialized, sized from bounded geometry, and used on one stream.
        unsafe {
            device
                .stream
                .launch_builder(&clear)
                .arg(&mut keys)
                .arg(&geometry.slots)
                .launch(launch_config(geometry.slots))?;
            device
                .stream
                .launch_builder(&seed)
                .arg(&mut scratch)
                .arg(&params)
                .arg(&generator)
                .arg(&1u64)
                .arg(&threads)
                .arg(&1u32)
                .launch(launch_config(threads))?;
        }
        Self::check_seeds(&device, &reference, &scratch, threads, &geometry, true)?;
        // SAFETY: mask is slots-1 for a power-of-two table at half load;
        // builders write only 1..=babies and report insertion/probe failures.
        for begin in (0..u64::from(geometry.babies)).step_by(count * 32) {
            let end = (begin + count as u64 * 32).min(u64::from(geometry.babies));
            unsafe {
                device
                    .stream
                    .launch_builder(&build)
                    .arg(&mut scratch)
                    .arg(&params)
                    .arg(&baby_delta)
                    .arg(&mut keys)
                    .arg(&mut values)
                    .arg(&(geometry.slots - 1))
                    .arg(&geometry.babies)
                    .arg(&begin)
                    .arg(&end)
                    .arg(&threads)
                    .arg(&mut error)
                    .launch(launch_config(threads))?;
            }
        }
        if device.stream.clone_dtoh(&error)?[0] != 0 {
            return Err("BSGS table insertion failed".into());
        }
        // SAFETY: independent seed buffer has threads*8 complete states.
        unsafe {
            device
                .stream
                .launch_builder(&seed)
                .arg(&mut seeds)
                .arg(&params)
                .arg(&generator)
                .arg(&geometry.stride)
                .arg(&threads)
                .arg(&0u32)
                .launch(launch_config(threads))?;
        }
        Self::check_seeds(&device, &reference, &seeds, threads, &geometry, false)?;
        Ok(Self {
            device,
            reference,
            geometry,
            threads,
            params,
            keys,
            values,
            seeds,
            scratch,
            search,
            delta,
            last_giants: 0,
        })
    }
    fn check_seeds(
        device: &Device,
        r: &Reference,
        data: &CudaSlice<Walk>,
        threads: u32,
        g: &Geometry,
        baby: bool,
    ) -> Result<()> {
        let raw = device.stream.clone_dtoh(data)?;
        let words: Vec<u32> = raw
            .iter()
            .flat_map(|w| [w.x, w.y, w.a, w.b].into_iter().flat_map(|u| u.0))
            .collect();
        for index in [
            0,
            1,
            2,
            7,
            8,
            15,
            31,
            threads as usize,
            raw.len() / 2,
            raw.len() - 1,
        ] {
            let tid = index % threads as usize;
            let i = index / threads as usize;
            let fields: [U; 4] = std::array::from_fn(|k| {
                U(std::array::from_fn(|j| {
                    words[(i * 12 + k * 3 + j) * threads as usize + tid]
                }))
            });
            let actual = r.point(Walk {
                x: fields[0],
                y: fields[1],
                a: fields[2],
                b: fields[3],
            });
            let scalar = if baby {
                index as u64 + 1
            } else {
                (g.order - (index as u64 * g.stride) % g.order) % g.order
            };
            if actual != r.group.scale(&r.group.generator(), &BigUint::from(scalar)) {
                return Err("BSGS device seed differs from CPU scalar multiplication".into());
            }
        }
        Ok(())
    }
    pub(crate) fn solve(&mut self, target: &Point) -> Result<BigUint> {
        self.reference.group.validate(target)?;
        let q = self
            .reference
            .encode(target.clone(), BigUint::zero(), BigUint::zero());
        let mut answer = self.device.stream.alloc_zeros::<u32>(4)?;
        self.last_giants = 0;
        let chunk = u64::from(self.threads) * BATCH as u64 * 4;
        for begin in (0..u64::from(self.geometry.giants)).step_by(chunk as usize) {
            let end = (begin + chunk).min(u64::from(self.geometry.giants));
            // SAFETY: immutable half-full table and seeds were completed on this
            // stream; each chunk advances only this invocation's scratch buffer.
            unsafe {
                self.device
                    .stream
                    .launch_builder(&self.search)
                    .arg(&self.seeds)
                    .arg(&mut self.scratch)
                    .arg(&self.params)
                    .arg(&q)
                    .arg(&self.delta)
                    .arg(&self.keys)
                    .arg(&self.values)
                    .arg(&(self.geometry.slots - 1))
                    .arg(&u64::from(self.geometry.giants))
                    .arg(&begin)
                    .arg(&end)
                    .arg(&self.threads)
                    .arg(&mut answer)
                    .launch(launch_config(self.threads))?;
            }
            self.last_giants = end;
            let answer = self.device.stream.clone_dtoh(&answer)?;
            if answer[3] != 0 {
                return Err("BSGS hash lookup exceeded probe limit".into());
            }
            if answer[0] == 0 {
                continue;
            }
            if answer[0] != 1 {
                return Err("invalid BSGS candidate flag".into());
            }
            for scalar in self.geometry.recover(answer[1], answer[2])? {
                let scalar = BigUint::from(scalar);
                if self
                    .reference
                    .group
                    .scale(&self.reference.group.generator(), &scalar)
                    == *target
                {
                    return Ok(scalar);
                }
            }
            return Err("BSGS candidate failed original-group scalar verification".into());
        }
        Err("complete BSGS interval search found no candidate".into())
    }
    pub(crate) fn threads(&self) -> usize {
        self.threads as usize
    }
    pub(crate) fn prewarm(&mut self) -> Result<()> {
        let generator = self.reference.group.generator();
        if self.solve(&generator)? != BigUint::one() {
            return Err("prepared BSGS generator check failed".into());
        }
        Ok(())
    }
    pub(crate) fn last_operations(&self) -> u64 {
        if self.last_giants == 0 {
            return 0;
        }
        let batch = u64::from(self.threads) * BATCH as u64;
        batch
            * (self.last_giants.div_ceil(batch)
                + u64::from(self.last_giants < u64::from(self.geometry.giants)))
    }
}

pub(crate) fn run(args: Args) -> Result<()> {
    use crate::{protocol::*, runtime, Proof, ENGINE_REVISION, SCHEMA};
    use ecdlp_core::{
        curves::canonical_message, keygen::derive_public_key, verify::sign_with_scalar,
    };
    let started = Instant::now();
    let id = CurveId::from_str(&args.curve).ok_or("invalid curve")?;
    let _geometry = Geometry::new(id, args.baby_bits)?;
    let series = !args.beacon_series.is_empty();
    let expected_round = if series {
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
    if args.out.as_ref().is_some_and(|path| path.exists()) {
        return Err("proof already exists".into());
    }
    // Preparation receives only public, fixed curve parameters. The actual
    // signed beacon and derived target are first read after this completes.
    let preparation = Instant::now();
    let mut engine = Prepared::new(id, args.device, args.baby_bits, args.gpu_threads)?;
    prewarm_beacon_verification();
    let prepare_seconds = preparation.elapsed().as_secs_f64();
    for (input_index, input) in inputs.into_iter().enumerate() {
        let online = Instant::now();
        let beacon: Beacon = match input {
            Some(path) => serde_json::from_str(&read_bounded(path)?)?,
            None => fetch_beacon(expected_round.ok_or("missing requested round")?)?,
        };
        if expected_round.is_some_and(|round| round != beacon.round) {
            return Err("beacon differs from requested daily round".into());
        }
        let round = beacon.round;
        validate_daily_round(round)?;
        verify_beacon(&beacon)?;
        let public_key = derive_public_key(id, round, &randomness_bytes(&beacon.randomness)?)?;
        let path = args.out.clone().unwrap_or_else(|| {
            args.out_dir
                .clone()
                .unwrap_or_else(|| std::path::PathBuf::from("proofs"))
                .join(format!("{}-{round}-bsgs-{}.json", args.curve, args.handle))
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
        let scalar = engine.solve(&target)?;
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
            total_ops: engine.last_operations(),
            threads: args.gpu_threads as usize,
            engine_revision: format!("{ENGINE_REVISION}+cuda-bsgs-negation-experimental-v1"),
        };
        crate::verify(&proof)?;
        crate::save_new(&path, &proof)?;
        let online_seconds = online.elapsed().as_secs_f64();
        println!(
            "{}",
            serde_json::json!({"curve":id.as_str(),"round":round,"proof":path,"preparation_seconds":prepare_seconds,"search_seconds":search_seconds,"online_complete_seconds":online_seconds,"session_elapsed_seconds":started.elapsed().as_secs_f64(),"submitted":false,"experimental":true,"prepared_before_beacon":true,"table_reused":input_index>0})
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_series_requires_an_identity_and_distinct_output_mode() {
        use clap::Parser;
        let valid = [
            "ecdlp",
            "cuda-bsgs",
            "--curve",
            "ecdlp-52",
            "--handle",
            "TEST",
            "--beacon-series",
            "day1.json",
            "day2.json",
            "--out-dir",
            "results",
        ];
        assert!(crate::Cli::try_parse_from(valid).is_ok());
        assert!(
            crate::Cli::try_parse_from(valid.into_iter().chain(["--date", "2026-12-11"])).is_err()
        );
        assert!(
            crate::Cli::try_parse_from(valid.into_iter().chain(["--out", "one.json"])).is_err()
        );
        assert!(crate::Cli::try_parse_from([
            "ecdlp",
            "cuda-bsgs",
            "--curve",
            "ecdlp-52",
            "--handle",
            "TEST",
            "--beacon-series",
            "day1.json"
        ])
        .is_err());
        assert!(crate::Cli::try_parse_from(["ecdlp", "cuda-bsgs", "--curve", "ecdlp-52"]).is_err());
    }
    extern "C" {
        fn host_bsgs_multiply(
            g: *const Walk,
            scalars: *const u64,
            output: *mut Walk,
            params: *const Params,
            count: u32,
        );
        fn host_bsgs_seed(
            states: *mut u32,
            params: *const Params,
            g: *const Walk,
            stride: u64,
            threads: u32,
            baby: u32,
        );
        fn host_bsgs_build(
            states: *mut u32,
            params: *const Params,
            delta: *const Walk,
            keys: *mut u64,
            values: *mut u32,
            mask: u32,
            babies: u32,
            threads: u32,
            error: *mut u32,
        );
        fn host_bsgs_search(
            seeds: *const u32,
            states: *mut u32,
            params: *const Params,
            q: *const Walk,
            delta: *const Walk,
            keys: *const u64,
            values: *const u32,
            mask: u32,
            giants: u64,
            start: u64,
            end: u64,
            threads: u32,
            answer: *mut u32,
        );
    }
    const IDS: [CurveId; 4] = [
        CurveId::Ecdlp36,
        CurveId::Ss36,
        CurveId::Ecdlp52,
        CurveId::Ss52,
    ];
    #[test]
    fn exact_seed_formulas_match_independent_affine_arithmetic() {
        for id in IDS {
            let r = Reference::new(id).unwrap();
            let n = r.c.n.to_u64().unwrap();
            let g = r.encode(r.group.generator(), BigUint::zero(), BigUint::zero());
            let scalars = [
                0,
                1,
                2,
                3,
                7,
                8,
                255,
                256,
                65535,
                65536,
                1 << 26,
                n / 2,
                n - 1,
                n,
                n + 1,
                2 * n - 1,
            ];
            let mut output = vec![Walk::default(); scalars.len()];
            // SAFETY: equal initialized input/output counts and matching repr(C).
            unsafe {
                host_bsgs_multiply(
                    &g,
                    scalars.as_ptr(),
                    output.as_mut_ptr(),
                    &r.params,
                    scalars.len() as u32,
                );
            }
            for (k, w) in scalars.into_iter().zip(output) {
                assert_eq!(
                    r.point(w),
                    r.group.scale(&r.group.generator(), &BigUint::from(k)),
                    "{} scalar {k}",
                    id.as_str()
                );
            }
        }
    }
    #[test]
    fn production_table_and_lookup_find_both_signs_identity_and_wrapped_scalars() {
        const THREADS: u32 = 2;
        const BABIES: u32 = 1024;
        const SLOTS: u32 = 2 * BABIES;
        let count = THREADS as usize * BATCH;
        for id in IDS {
            let r = Reference::new(id).unwrap();
            let n = r.c.n.to_u64().unwrap();
            let g = Geometry {
                babies: BABIES,
                slots: SLOTS,
                stride: u64::from(BABIES) * 2 + 1,
                giants: 72,
                order: n,
            };
            let encode = |scalar: u64| {
                r.encode(
                    r.group.scale(&r.group.generator(), &BigUint::from(scalar)),
                    BigUint::zero(),
                    BigUint::zero(),
                )
            };
            let generator = encode(1);
            let mut states = vec![0u32; count * 12];
            let mut seeds = vec![0u32; count * 12];
            let mut keys = vec![u64::MAX; SLOTS as usize];
            let mut values = vec![0u32; SLOTS as usize];
            let mut error = 0u32;
            // SAFETY: initialized SoA buffers have threads*8*12 words and
            // table bounds match the supplied power-of-two mask exactly.
            unsafe {
                host_bsgs_seed(states.as_mut_ptr(), &r.params, &generator, 1, THREADS, 1);
                host_bsgs_build(
                    states.as_mut_ptr(),
                    &r.params,
                    &encode(count as u64),
                    keys.as_mut_ptr(),
                    values.as_mut_ptr(),
                    SLOTS - 1,
                    BABIES,
                    THREADS,
                    &mut error,
                );
                host_bsgs_seed(
                    seeds.as_mut_ptr(),
                    &r.params,
                    &generator,
                    g.stride,
                    THREADS,
                    0,
                );
            }
            assert_eq!(error, 0);
            assert_eq!(
                keys.iter().filter(|&&x| x != u64::MAX).count(),
                BABIES as usize
            );
            let mut seen = vec![false; BABIES as usize + 1];
            for (&key, &j) in keys.iter().zip(&values) {
                if key == u64::MAX {
                    continue;
                }
                assert!((1..=BABIES).contains(&j));
                assert!(!seen[j as usize]);
                seen[j as usize] = true;
                let w = encode(u64::from(j));
                assert_eq!(key, u64::from(w.x.0[0]) | (u64::from(w.x.0[1]) << 32));
            }
            let delta = encode((n - (count as u64 * g.stride) % n) % n);
            for scalar in [
                0,
                1,
                u64::from(BABIES),
                g.stride - 1,
                g.stride,
                17 * g.stride + 45,
                17 * g.stride - 45,
                71 * g.stride + u64::from(BABIES),
                n - 1,
                n - u64::from(BABIES),
            ] {
                let mut answer = [0u32; 4];
                // SAFETY: bounded giant interval, initialized table, distinct
                // immutable seeds and mutable scratch/answer storage.
                for begin in (0..u64::from(g.giants)).step_by(count) {
                    let end = (begin + count as u64).min(u64::from(g.giants));
                    unsafe {
                        host_bsgs_search(
                            seeds.as_ptr(),
                            states.as_mut_ptr(),
                            &r.params,
                            &encode(scalar),
                            &delta,
                            keys.as_ptr(),
                            values.as_ptr(),
                            SLOTS - 1,
                            u64::from(g.giants),
                            begin,
                            end,
                            THREADS,
                            answer.as_mut_ptr(),
                        );
                    }
                }
                assert_eq!(answer[3], 0);
                assert_eq!(answer[0], 1, "{} scalar {scalar}", id.as_str());
                assert!(g.recover(answer[1], answer[2]).unwrap().contains(&scalar));
            }
        }
    }
    #[test]
    fn centered_intervals_cover_the_full_order_and_recover_both_signs() {
        for id in [
            CurveId::Ecdlp36,
            CurveId::Ss36,
            CurveId::Ecdlp52,
            CurveId::Ss52,
        ] {
            let g = Geometry::new(id, None).unwrap();
            assert!(u64::from(g.giants) * g.stride >= g.order);
            assert!(u64::from(g.giants - 1) * g.stride < g.order);
            for d in [
                0,
                1,
                u64::from(g.babies),
                g.stride - 1,
                g.order / 2,
                g.order - 1,
            ] {
                let i = ((d + u64::from(g.babies)) / g.stride) % u64::from(g.giants);
                // The last wrapped interval can also be represented at i=0.
                let center = (i * g.stride) % g.order;
                let distance = (d + g.order - center) % g.order;
                let j = distance.min(g.order - distance);
                assert!(j <= u64::from(g.babies));
                assert!(g.recover(i as u32, j as u32).unwrap().contains(&d));
            }
            assert!(g.recover(g.giants, 0).is_err());
            assert!(g.recover(0, g.babies + 1).is_err());
        }
        assert!(Geometry::new(CurveId::Ecdlp64, None).is_err());
        assert!(Geometry::new(CurveId::Ecdlp52, Some(8)).is_err());
    }
}
