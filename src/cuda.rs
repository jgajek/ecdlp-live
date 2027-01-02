//! Optional native CUDA rho. GPU results are untrusted until CPU verification.
use crate::{general::Point, Result};
use cudarc::{
    driver::{
        CudaContext, CudaFunction, CudaModule, CudaSlice, CudaStream, DeviceRepr, LaunchConfig,
        PushKernelArg, ValidAsZeroBits,
    },
    nvrtc::{compile_ptx_with_opts, CompileOptions, Ptx},
};
use ecdlp_core::{curves::CurveId, rho::SplitMix64};
use num_bigint::BigUint;
use num_traits::{One, Zero};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{self, BufReader, BufWriter, Write},
    path::Path,
    sync::{Arc, OnceLock},
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const SOURCE: &str = include_str!("cuda_kernel.cu");
const BATCH: usize = 8;
const CAPACITY: usize = 65536;

// Keep the existing launch cadence, but reserve four times the expected
// one-step output for dense small-curve walks. At 131,072 threads and
// dp_bits=4, the old 65,536-slot buffer equaled the mean and overflowed often.
fn search_output_capacity(gpu_threads: u32, dp_bits: u32) -> usize {
    let walks_per_iteration = gpu_threads as usize * BATCH;
    let expected = walks_per_iteration.div_ceil(1usize << dp_bits);
    CAPACITY.max((expected * 4).min(walks_per_iteration))
}
/// Consecutive periodic checkpoint failures tolerated before a search stops.
const MAX_CHECKPOINT_FAILURES: u32 = 3;
const SCHEMA: &str = "ecdlp-participant/cuda-mont96/v1";
const CUBIC_SCHEMA: &str = "ecdlp-participant/cuda-mont96-bn96-cubic-orbit/v4";
const NEGATION_SCHEMA: &str = "ecdlp-participant/cuda-mont96-negation-orbit/v2";
/// opt4: two interleaved walk batches per CUDA thread (opt-in, see x2_selection).
const SOURCE_X2: &str = concat!(
    include_str!("cuda_kernel.cu"),
    "\n",
    include_str!("cuda/shared_kernel_helpers.cu"),
    "\n",
    include_str!("cuda/l2_kernel.cu"),
    "\n",
    include_str!("cuda/l2x2_kernel.cu")
);
/// Largest logical thread count (8 walks each) accepted by the solver.
const MAX_GPU_THREADS: u32 = 262144;
fn x2_kernels() -> std::result::Result<Arc<Ptx>, String> {
    static PTX: OnceLock<std::result::Result<Arc<Ptx>, String>> = OnceLock::new();
    PTX.get_or_init(|| {
        compile_ptx_with_opts(
            SOURCE_X2,
            CompileOptions {
                arch: Some("compute_75"),
                options: vec!["--std=c++14".into()],
                ..Default::default()
            },
        )
        .map(Arc::new)
        .map_err(|e| e.to_string())
    })
    .clone()
}
/// x2 kernel variants: "" (uncapped), "_r96", "_r128", "_r160" (__maxnreg__
/// caps) and "_noshare" (uncapped, one inversion per batch instead of a
/// shared one).
pub(crate) const X2_VARIANTS: [&str; 5] = ["", "_r96", "_r128", "_r160", "_noshare"];
/// Plain and negation-orbit L2 walks use two batches per CUDA thread by default.
/// ECDLP_CUDA_WALKS_PER_THREAD=1 selects the original one-batch kernel;
/// ECDLP_CUDA_X2_VARIANT=r96|r128|r160|noshare selects an x2 variant.
fn select_x2(mode: Option<&str>, variant: &str, supported: bool) -> Result<Option<&'static str>> {
    match mode {
        None | Some("") if !supported => return Ok(None),
        None | Some("") | Some("2") => {}
        Some("1") => return Ok(None),
        Some(v) => {
            return Err(format!("ECDLP_CUDA_WALKS_PER_THREAD must be 1 or 2, not {v}").into())
        }
    }
    if !supported {
        return Err(
            "ECDLP_CUDA_WALKS_PER_THREAD=2 supports only the plain and negation-orbit L2 walks"
                .into(),
        );
    }
    let v = variant;
    let want = if v.is_empty() {
        String::new()
    } else {
        format!("_{v}")
    };
    X2_VARIANTS
        .iter()
        .copied()
        .find(|s| *s == want)
        .map(Some)
        .ok_or_else(|| format!("unknown ECDLP_CUDA_X2_VARIANT {v}").into())
}

pub(crate) fn x2_selection(supported: bool) -> Result<Option<&'static str>> {
    let mode = std::env::var("ECDLP_CUDA_WALKS_PER_THREAD");
    let variant = std::env::var("ECDLP_CUDA_X2_VARIANT").unwrap_or_default();
    select_x2(mode.as_deref().ok(), &variant, supported)
}
fn x2_launch(threads: u32) -> LaunchConfig {
    LaunchConfig {
        grid_dim: (threads.div_ceil(2).div_ceil(128), 1, 1),
        block_dim: (128, 1, 1),
        shared_mem_bytes: 0,
    }
}
pub(crate) mod bsgs;
pub(crate) mod precomp;
mod resident;

fn compiled_kernels() -> Result<Arc<Ptx>> {
    static PTX: OnceLock<resident::Resident<Ptx>> = OnceLock::new();
    PTX.get_or_init(|| resident::Resident::new(1)).get(0, || {
        Ok(compile_ptx_with_opts(
            SOURCE,
            CompileOptions {
                arch: Some("compute_75"),
                options: vec!["--std=c++14".into()],
                ..Default::default()
            },
        )?)
    })
}
pub fn devices() -> Result<serde_json::Value> {
    use cudarc::driver::{
        result,
        sys::CUdevice_attribute::{
            CU_DEVICE_ATTRIBUTE_COMPUTE_CAPABILITY_MAJOR,
            CU_DEVICE_ATTRIBUTE_COMPUTE_CAPABILITY_MINOR,
        },
    };
    // SAFETY: only probes whether the driver's dynamic library is available.
    if !unsafe { cudarc::driver::sys::is_culib_present() } {
        return Err("NVIDIA CUDA driver unavailable".into());
    }
    result::init()?;
    let mut devices = Vec::new();
    for index in 0..result::device::get_count()? {
        let device = result::device::get(index)?;
        // SAFETY: the device handle was returned by CUDA's successful get call.
        let (major, minor, memory) = unsafe {
            (
                result::device::get_attribute(
                    device,
                    CU_DEVICE_ATTRIBUTE_COMPUTE_CAPABILITY_MAJOR,
                )?,
                result::device::get_attribute(
                    device,
                    CU_DEVICE_ATTRIBUTE_COMPUTE_CAPABILITY_MINOR,
                )?,
                result::device::total_mem(device)?,
            )
        };
        devices.push(serde_json::json!({"index":index,"name":result::device::get_name(device)?,"compute_major":major,
            "compute_minor":minor,"memory_bytes":memory,"supported":major*10+minor>=75}));
    }
    Ok(serde_json::json!({"devices":devices}))
}
use crate::walk96::*;
pub use crate::walk96::{default_dp, CURVES};
// SAFETY: repr(C), initialized u32 fields only; layouts match CUDA.
unsafe impl DeviceRepr for U {}
unsafe impl DeviceRepr for Walk {}
unsafe impl DeviceRepr for Params {}
// SAFETY: all-zero bit patterns are valid initialized u32 fields.
unsafe impl ValidAsZeroBits for U {}
unsafe impl ValidAsZeroBits for Walk {}

struct Device {
    context: Arc<CudaContext>,
    stream: Arc<CudaStream>,
    block_inv: bool,
    walk: CudaFunction,
    cubic_walk: CudaFunction,
    cubic_initial: CudaFunction,
    negation_walk: CudaFunction,
    negation_initial: CudaFunction,
    legacy_walk: CudaFunction,
    arithmetic: CudaFunction,
    batch_test: CudaFunction,
    initialize: CudaFunction,
    x2_module: OnceLock<std::result::Result<Arc<CudaModule>, String>>,
}

/// A persistent device search stream; collision storage lives in the coordinator.
pub(crate) struct ClusterDevice {
    device: Arc<Device>,
    states: CudaSlice<u32>,
    prefix: CudaSlice<u32>,
    table: CudaSlice<Walk>,
    params: CudaSlice<Params>,
    output: CudaSlice<Walk>,
    output_capacity: u32,
    count: CudaSlice<u32>,
    overflow: CudaSlice<u32>,
    threads: u32,
    dp: u32,
    iterations: u32,
    iteration_cap: u32,
    reference: Reference,
    target: Point,
    nonce: u64,
    reseeds: u64,
    age: u64,
}
impl ClusterDevice {
    pub(crate) fn new(
        r: &Reference,
        target: &Point,
        seed: u64,
        nonce: u64,
        index: usize,
        threads: u32,
        dp: u32,
    ) -> Result<Self> {
        if !(128..=131072).contains(&threads) || !(1..=30).contains(&dp) {
            return Err("invalid GPU worker limits".into());
        }
        r.group.validate(target)?;
        let device = Device::new(index)?;
        device.check(r, target)?;
        eprintln!(
            "Persistent GPU worker on device {index}: {}; self-test passed",
            device.context.name()?
        );
        let table = device.stream.clone_htod(&r.table(target, seed))?;
        let params = device.stream.clone_htod(&[r.params])?;
        let states = device.initial_states(r, target, nonce, threads, &params)?;
        let prefix = device
            .stream
            .alloc_zeros::<u32>(threads as usize * BATCH * 3)?;
        let output_capacity = u32::try_from(search_output_capacity(threads, dp))?;
        let output = device
            .stream
            .alloc_zeros::<Walk>(output_capacity as usize)?;
        let count = device.stream.alloc_zeros::<u32>(1)?;
        let overflow = device.stream.alloc_zeros::<u32>(1)?;
        let iteration_cap = ((CAPACITY as u64 * (1u64 << dp))
            / (u64::from(threads) * BATCH as u64 * 4))
            .clamp(1, 32) as u32;
        Ok(Self {
            device,
            states,
            prefix,
            table,
            params,
            output,
            output_capacity,
            count,
            overflow,
            threads,
            dp,
            iterations: 1,
            iteration_cap,
            reference: r.clone(),
            target: target.clone(),
            nonce,
            reseeds: 0,
            age: 0,
        })
    }
    pub(crate) fn next(&mut self) -> Result<(Vec<Walk>, u64)> {
        self.device.stream.memcpy_htod(&[0u32], &mut self.count)?;
        self.device
            .stream
            .memcpy_htod(&[0u32], &mut self.overflow)?;
        let started = Instant::now();
        // SAFETY: buffers retain the production SoA/table/output layouts for
        // this stream, and count/overflow are initialized before every launch.
        unsafe {
            self.device
                .stream
                .launch_builder(&self.device.walk)
                .arg(&mut self.states)
                .arg(&mut self.prefix)
                .arg(&self.table)
                .arg(&self.params)
                .arg(&mut self.output)
                .arg(&mut self.count)
                .arg(&mut self.overflow)
                .arg(&self.output_capacity)
                .arg(&self.threads)
                .arg(&self.iterations)
                .arg(&((1u32 << self.dp) - 1))
                .launch(LaunchConfig {
                    grid_dim: (self.threads.div_ceil(128), 1, 1),
                    block_dim: (128, 1, 1),
                    shared_mem_bytes: 0,
                })?;
        }
        let count = self.device.stream.clone_dtoh(&self.count)?[0] as usize;
        if self.device.stream.clone_dtoh(&self.overflow)?[0] != 0
            || count > self.output_capacity as usize
        {
            return Err(
                "GPU worker output overflow; increase DP bits or reduce GPU threads".into(),
            );
        }
        let records = if count == 0 {
            Vec::new()
        } else {
            self.device.stream.clone_dtoh(&self.output.slice(..count))?
        };
        let ops = u64::from(self.threads) * BATCH as u64 * u64::from(self.iterations);
        self.age += u64::from(self.iterations);
        if self.age > 32 * (1u64 << self.dp) {
            self.reseeds = self
                .reseeds
                .checked_add(1)
                .ok_or("GPU worker reseed counter overflow")?;
            self.states = self.device.initial_states(
                &self.reference,
                &self.target,
                self.nonce.wrapping_add(self.reseeds),
                self.threads,
                &self.params,
            )?;
            self.age = 0;
        }
        if started.elapsed() < Duration::from_millis(40) {
            self.iterations = (self.iterations * 2).min(self.iteration_cap);
        } else if started.elapsed() > Duration::from_millis(100) {
            self.iterations = (self.iterations / 2).max(1);
        }
        Ok((records, ops))
    }
}

// Bounded diagnostic replay, before a job reaches its reseed boundary.
fn check_initial_batch(
    job: &mut ClusterDevice,
    r: &Reference,
    states: &mut [Walk],
    table: &[Walk],
) -> Result<()> {
    let iterations = job.iterations;
    if job.age + u64::from(iterations) > 32 * (1u64 << job.dp) {
        return Err("CUDA diagnostic crossed its initial-state bound".into());
    }
    let (mut points, _) = job.next()?;
    let mut expected = Vec::new();
    for _ in 0..iterations {
        for state in &mut *states {
            let t = table[selector(*state)];
            *state = r.encode(
                r.group.plus(&r.point(*state), &r.point(t)),
                (integer(state.a) + integer(t.a)) % &r.c.n,
                (integer(state.b) + integer(t.b)) % &r.c.n,
            );
            if (state.x != U::default() || state.y != U::default())
                && state.x.0[0] & ((1u32 << job.dp) - 1) == 0
            {
                expected.push(*state);
            }
        }
    }
    points.sort_unstable();
    expected.sort_unstable();
    if points != expected {
        return Err("CUDA assignment output differs from independent CPU replay".into());
    }
    Ok(())
}

/// Prepare the selected devices before an agent receives its first assignment.
/// This private test job never reaches the uploader or any job's operation count.
pub(crate) fn prewarm(devices: &[usize]) -> Result<()> {
    if devices.is_empty()
        || devices.len() > 16
        || devices
            .iter()
            .enumerate()
            .any(|(i, d)| devices[..i].contains(d))
    {
        return Err("choose 1–16 distinct CUDA devices for prewarming".into());
    }
    let results = std::thread::scope(|scope| {
        let handles: Vec<_> = devices
            .iter()
            .map(|&index| {
                scope.spawn(move || {
                    (|| -> Result<()> {
                        let r = Reference::new(CurveId::Ecdlp36)?;
                        let target = r.group.generator();
                        let mut job = ClusterDevice::new(&r, &target, 42, 43, index, 128, 8)?;
                        let mut states = r.states(&target, 43, 128 * BATCH);
                        check_initial_batch(&mut job, &r, &mut states, &r.table(&target, 42))?;
                        eprintln!("CUDA device {index} prepared for the next verified assignment");
                        Ok(())
                    })()
                    .map_err(|e| e.to_string())
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err("CUDA prewarming thread panicked".into()))
            })
            .collect::<Vec<_>>()
    });
    for result in results {
        result?;
    }
    Ok(())
}
impl Device {
    fn new(index: usize) -> Result<Arc<Self>> {
        Self::new_variant(index, false)
    }
    fn new_variant(index: usize, p96_special: bool) -> Result<Arc<Self>> {
        static DEVICES: OnceLock<resident::Resident<Device>> = OnceLock::new();
        let block_inv = std::env::var("ECDLP_CUDA_BLOCK_INV").as_deref() == Ok("1");
        // Cache ordinary/P96 arithmetic and ordinary/cooperative inversions
        // separately for at most 16 devices.
        // Additional callers remain valid but receive an uncached session.
        let key = index
            .checked_mul(4)
            .and_then(|n| n.checked_add(usize::from(p96_special) * 2 + usize::from(block_inv)))
            .ok_or("CUDA device index overflow")?;
        DEVICES
            .get_or_init(|| resident::Resident::new(64))
            .get(key, || Self::open(index, p96_special, block_inv))
    }
    fn open(index: usize, p96_special: bool, block_inv: bool) -> Result<Self> {
        // SAFETY: these only probe library availability; CUDA retains its own handles.
        if !unsafe { cudarc::driver::sys::is_culib_present() } {
            return Err(
                "NVIDIA CUDA driver unavailable; install the NVIDIA driver on the GPU machine"
                    .into(),
            );
        }
        if !unsafe { cudarc::nvrtc::sys::is_culib_present() } {
            return Err("NVRTC unavailable; install CUDA Toolkit 12.x and add its bin directory to PATH (lib64 on Linux)".into());
        }
        let context = CudaContext::new(index)?;
        use cudarc::driver::sys::CUdevice_attribute::{
            CU_DEVICE_ATTRIBUTE_COMPUTE_CAPABILITY_MAJOR,
            CU_DEVICE_ATTRIBUTE_COMPUTE_CAPABILITY_MINOR,
        };
        let major = context.attribute(CU_DEVICE_ATTRIBUTE_COMPUTE_CAPABILITY_MAJOR)?;
        let minor = context.attribute(CU_DEVICE_ATTRIBUTE_COMPUTE_CAPABILITY_MINOR)?;
        if major * 10 + minor < 75 {
            return Err("CUDA backend requires compute capability 7.5 or newer".into());
        }
        let stream = context.default_stream();
        let module = context.load_module((*compiled_kernels()?).clone())?;
        let sequence_ptx = if block_inv {
            bsgs::block_kernels(p96_special)?
        } else if p96_special {
            bsgs::p96_kernels()?
        } else {
            bsgs::kernels()?
        };
        let sequence_module = context.load_module((*sequence_ptx).clone())?;
        let arithmetic = if p96_special {
            sequence_module.load_function("arithmetic")?
        } else {
            module.load_function("arithmetic")?
        };
        let batch_test = if p96_special {
            sequence_module.load_function("batch_test")?
        } else {
            module.load_function("batch_test")?
        };
        Ok(Self {
            context,
            stream,
            block_inv,
            walk: sequence_module.load_function("l2_walk")?,
            cubic_walk: sequence_module.load_function("l2_walk_cubic_orbit")?,
            cubic_initial: sequence_module.load_function("l2_canonicalize_initial")?,
            negation_walk: sequence_module.load_function("l2_walk_negation_orbit")?,
            negation_initial: sequence_module.load_function("l2_canonicalize_initial_negation")?,
            legacy_walk: module.load_function("walk")?,
            arithmetic,
            batch_test,
            initialize: sequence_module.load_function("rho_sequence")?,
            x2_module: OnceLock::new(),
        })
    }
    fn initial_states(
        &self,
        r: &Reference,
        target: &Point,
        nonce: u64,
        threads: u32,
        params: &CudaSlice<Params>,
    ) -> Result<CudaSlice<u32>> {
        if !(128..=MAX_GPU_THREADS).contains(&threads) {
            return Err("invalid GPU initialization dimensions".into());
        }
        if self.block_inv && !threads.is_multiple_of(128) {
            return Err("cooperative CUDA inversion requires a multiple of 128 GPU threads".into());
        }
        let origin = r.states(target, nonce, 1)[0];
        let generator = r.encode(r.group.generator(), BigUint::zero(), BigUint::zero());
        let mut states = self
            .stream
            .alloc_zeros::<u32>(threads as usize * BATCH * 12)?;
        // SAFETY: output has threads*8*12 words in the legacy SoA layout.
        // Both points and the matching parameters come from the CPU reference;
        // the largest index is below 2^20 and every supported group order.
        unsafe {
            self.stream
                .launch_builder(&self.initialize)
                .arg(&mut states)
                .arg(params)
                .arg(&origin)
                .arg(&generator)
                .arg(&threads)
                .launch(LaunchConfig {
                    grid_dim: (threads.div_ceil(128), 1, 1),
                    block_dim: (128, 1, 1),
                    shared_mem_bytes: 0,
                })?;
        }
        // Complete initialization before reporting setup time or starting a
        // search; surface asynchronous launch failures at this boundary too.
        self.stream.synchronize()?;
        Ok(states)
    }
    fn canonicalize_initial(
        &self,
        states: &mut CudaSlice<u32>,
        phases: &mut CudaSlice<u32>,
        params: &CudaSlice<Params>,
        threads: u32,
        orbit: &CubicOrbit,
    ) -> Result<()> {
        // SAFETY: states and phases each contain eight complete SoA lanes per
        // thread; the kernel owns one thread's lanes and writes valid phases.
        unsafe {
            self.stream
                .launch_builder(if orbit.negation_only() {
                    &self.negation_initial
                } else {
                    &self.cubic_initial
                })
                .arg(states)
                .arg(phases)
                .arg(params)
                .arg(&threads)
                .arg(&orbit.beta_mont)
                .launch(LaunchConfig {
                    grid_dim: (threads.div_ceil(128), 1, 1),
                    block_dim: (128, 1, 1),
                    shared_mem_bytes: 0,
                })?;
        }
        self.stream.synchronize()?;
        Ok(())
    }
    fn check_initial_dimensions(&self, r: &Reference, target: &Point) -> Result<()> {
        let params = self.stream.clone_htod(&[r.params])?;
        // Run by cuda-check, not on every solve. The ordinary kernel exercises
        // a partial final block; the cooperative kernel requires full blocks.
        let dimensions = if self.block_inv {
            [128u32, 32768, 131072]
        } else {
            [129u32, 32768, 131072]
        };
        for threads in dimensions {
            for nonce in [43, u64::MAX] {
                let origin = r.states(target, nonce, 1)[0];
                let states = self.initial_states(r, target, nonce, threads, &params)?;
                let words = self.stream.clone_dtoh(&states)?;
                let t = threads as usize;
                for i in [0, 1, t - 1, t, t + 1, 7 * t, 8 * t - 1] {
                    let a = (integer(origin.a) + i) % &r.c.n;
                    let b = integer(origin.b);
                    let expected = r.encode(
                        r.group.plus(
                            &r.group.scale(&r.group.generator(), &a),
                            &r.group.scale(target, &b),
                        ),
                        a,
                        b,
                    );
                    let expected =
                        [expected.x.0, expected.y.0, expected.a.0, expected.b.0].concat();
                    for j in 0..12 {
                        if words[((i / t) * 12 + j) * t + i % t] != expected[j] {
                            return Err(format!(
                                "CUDA initialization dimension check failed: threads={threads}, index={i}, word={j}"
                            ).into());
                        }
                    }
                }
            }
        }
        Ok(())
    }
    fn check(&self, r: &Reference, target: &Point) -> Result<()> {
        let (a, b, expected) = arithmetic_vectors(r, 128);
        let da = self.stream.clone_htod(&a)?;
        let db = self.stream.clone_htod(&b)?;
        let params = self.stream.clone_htod(&[r.params])?;
        let mut out = self.stream.alloc_zeros::<U>(expected.len())?;
        // SAFETY: buffers/types match arithmetic's ABI; output is 4*n elements.
        unsafe {
            self.stream
                .launch_builder(&self.arithmetic)
                .arg(&da)
                .arg(&db)
                .arg(&mut out)
                .arg(&params)
                .arg(&(a.len() as u32))
                .launch(LaunchConfig::for_num_elems(a.len() as u32))?;
        }
        if self.stream.clone_dtoh(&out)? != expected {
            return Err("CUDA arithmetic self-test failed".into());
        }
        let (states, table, expected) = batch_vectors(r, target);
        let mut w = self.stream.clone_htod(&states)?;
        let dt = self.stream.clone_htod(&table)?;
        // SAFETY: exactly eight states and 64 table entries; one thread executes.
        unsafe {
            self.stream
                .launch_builder(&self.batch_test)
                .arg(&mut w)
                .arg(&dt)
                .arg(&params)
                // sm_120 (RTX 5090): batch_test allows at most 768 threads/block; cudarc's
                // for_num_elems uses 1024. One thread executes this test.
                .launch(LaunchConfig {
                    grid_dim: (1, 1, 1),
                    block_dim: (1, 1, 1),
                    shared_mem_bytes: 0,
                })?;
        }
        if self.stream.clone_dtoh(&w)? != expected {
            return Err("CUDA batch self-test failed".into());
        }
        // Exercise the production launch, SoA state layout and atomic DP buffer.
        // mask=0 deliberately emits every nonidentity point for comparison.
        let mut states = r.states(target, 44, 128 * BATCH);
        let input = soa(&states, 128);
        let table = r.table(target, 45);
        let mut expected_records = Vec::new();
        for _ in 0..2 {
            for w in &mut states {
                let t = table[selector(*w)];
                *w = r.encode(
                    r.group.plus(&r.point(*w), &r.point(t)),
                    (integer(w.a) + integer(t.a)) % &r.c.n,
                    (integer(w.b) + integer(t.b)) % &r.c.n,
                );
                if w.x != U::default() || w.y != U::default() {
                    expected_records.push(*w);
                }
            }
        }
        let mut device_states = self.initial_states(r, target, 44, 128, &params)?;
        let mut prefix = self.stream.alloc_zeros::<u32>(128 * BATCH * 3)?;
        if self.stream.clone_dtoh(&device_states)? != input {
            return Err("CUDA initial states differ from the independent CPU sequence".into());
        }
        let device_table = self.stream.clone_htod(&table)?;
        let mut records = self.stream.alloc_zeros::<Walk>(2048)?;
        let mut count = self.stream.alloc_zeros::<u32>(1)?;
        let mut overflow = self.stream.alloc_zeros::<u32>(1)?;
        // SAFETY: 128 threads * 8 walks * 2 iterations fit 2048 output records;
        // state and parameter layouts are identical to the production launch.
        unsafe {
            self.stream
                .launch_builder(&self.walk)
                .arg(&mut device_states)
                .arg(&mut prefix)
                .arg(&device_table)
                .arg(&params)
                .arg(&mut records)
                .arg(&mut count)
                .arg(&mut overflow)
                .arg(&2048u32)
                .arg(&128u32)
                .arg(&2u32)
                .arg(&0u32)
                .launch(LaunchConfig {
                    grid_dim: (1, 1, 1),
                    block_dim: (128, 1, 1),
                    shared_mem_bytes: 0,
                })?;
        }
        let n = self.stream.clone_dtoh(&count)?[0] as usize;
        if n != expected_records.len()
            || self.stream.clone_dtoh(&overflow)?[0] != 0
            || self.stream.clone_dtoh(&device_states)? != soa(&states, 128)
        {
            return Err("CUDA production walk/state/buffer self-test failed".into());
        }
        let mut actual_records = self.stream.clone_dtoh(&records.slice(..n))?;
        actual_records.sort_unstable();
        expected_records.sort_unstable();
        if actual_records != expected_records {
            return Err("CUDA distinguished-point buffer self-test failed".into());
        }
        Ok(())
    }
    fn check_orbit(&self, r: &Reference, target: &Point, orbit: &CubicOrbit) -> Result<()> {
        let threads = 128u32;
        let mask = 3u32;
        let mut states = r.states(target, 44, threads as usize * BATCH);
        let mut phases = Vec::with_capacity(states.len());
        for w in &mut states {
            let (canonical, phase) = orbit.canonical_position(r, *w);
            *w = canonical;
            phases.push(CubicOrbit::tag(*w, phase));
        }
        let table = orbit.phase_table(r, &r.table(target, 45))?;
        let mut expected = Vec::<(Walk, u32)>::new();
        let mut corrections = 0usize;
        for _ in 0..2 {
            for (w, tag) in states.iter_mut().zip(&mut phases) {
                let old = *w;
                let old_tag = *tag;
                let old_phase = old_tag & 7;
                let t = table[old_phase as usize * 64 + selector(*w)];
                let next = r.encode(
                    r.group.plus(&r.point(*w), &r.point(t)),
                    (integer(w.a) + integer(t.a)) % &r.c.n,
                    (integer(w.b) + integer(t.b)) % &r.c.n,
                );
                let (mut canonical, delta) = orbit.canonical_position(r, next);
                let mut phase = orbit.compose(old_phase, delta);
                let hash = CubicOrbit::fingerprint(canonical.x);
                let escape = (canonical.x != U::default() || canonical.y != U::default())
                    && (selector(canonical) == selector(old) || hash == old_tag >> 8);
                if escape {
                    let doubled = r.encode(
                        r.group.plus(&r.point(old), &r.point(old)),
                        (integer(old.a) * 2u32) % &r.c.n,
                        (integer(old.b) * 2u32) % &r.c.n,
                    );
                    let (corrected, delta) = orbit.canonical_position(r, doubled);
                    canonical = corrected;
                    phase = orbit.compose(old_phase, delta);
                    *tag = CubicOrbit::tag(canonical, phase);
                    corrections += 1;
                } else {
                    let age = (old_tag >> 3) & 31;
                    *tag = if age == 31 {
                        (hash << 8) | phase
                    } else {
                        (old_tag & 0xffff_ff00) | ((age + 1) << 3) | phase
                    };
                }
                *w = canonical;
                if (w.x != U::default() || w.y != U::default()) && w.x.0[0] & mask == 0 {
                    let normalized = orbit.normalize(r, *w, phase);
                    if r.expected(normalized, target) != r.point(normalized) {
                        return Err("CPU CUDA-orbit relation self-test failed".into());
                    }
                    expected.push((*w, phase));
                }
            }
        }
        if corrections == 0 {
            return Err("CPU CUDA-orbit self-test did not exercise cycle correction".into());
        }
        let params = self.stream.clone_htod(&[r.params])?;
        let table = self.stream.clone_htod(&table)?;
        let mut device_states = self.initial_states(r, target, 44, threads, &params)?;
        let mut device_phases = self.stream.alloc_zeros::<u32>(threads as usize * BATCH)?;
        self.canonicalize_initial(
            &mut device_states,
            &mut device_phases,
            &params,
            threads,
            orbit,
        )?;
        let mut expected_initial = r.states(target, 44, threads as usize * BATCH);
        let mut phases_initial = Vec::with_capacity(expected_initial.len());
        for w in &mut expected_initial {
            let (canonical, phase) = orbit.canonical_position(r, *w);
            *w = canonical;
            phases_initial.push(CubicOrbit::tag(*w, phase));
        }
        if self.stream.clone_dtoh(&device_states)? != soa(&expected_initial, threads as usize)
            || self.stream.clone_dtoh(&device_phases)? != phases_initial
        {
            return Err("CUDA orbit initial canonicalization failed".into());
        }
        let mut prefix = self
            .stream
            .alloc_zeros::<u32>(threads as usize * BATCH * 3)?;
        let mut output = self.stream.alloc_zeros::<Walk>(2048)?;
        let mut output_phases = self.stream.alloc_zeros::<u32>(2048)?;
        let mut count = self.stream.alloc_zeros::<u32>(1)?;
        let mut overflow = self.stream.alloc_zeros::<u32>(1)?;
        // SAFETY: two steps of 128*8 walks cannot exceed 2048 records.
        unsafe {
            self.stream
                .launch_builder(if orbit.negation_only() {
                    &self.negation_walk
                } else {
                    &self.cubic_walk
                })
                .arg(&mut device_states)
                .arg(&mut prefix)
                .arg(&mut device_phases)
                .arg(&table)
                .arg(&params)
                .arg(&mut output)
                .arg(&mut output_phases)
                .arg(&mut count)
                .arg(&mut overflow)
                .arg(&2048u32)
                .arg(&threads)
                .arg(&2u32)
                .arg(&mask)
                .arg(&orbit.beta_mont)
                .launch(LaunchConfig {
                    grid_dim: (threads.div_ceil(128), 1, 1),
                    block_dim: (128, 1, 1),
                    shared_mem_bytes: 0,
                })?;
        }
        let n = self.stream.clone_dtoh(&count)?[0] as usize;
        if n != expected.len()
            || self.stream.clone_dtoh(&overflow)?[0] != 0
            || self.stream.clone_dtoh(&device_states)? != soa(&states, threads as usize)
            || self.stream.clone_dtoh(&device_phases)? != phases
        {
            return Err("CUDA orbit DP/state self-test failed".into());
        }
        let raw = self.stream.clone_dtoh(&output.slice(..n))?;
        let phase = self.stream.clone_dtoh(&output_phases.slice(..n))?;
        let mut actual: Vec<_> = raw.into_iter().zip(phase).collect();
        actual.sort_unstable();
        expected.sort_unstable();
        if actual != expected {
            return Err("CUDA orbit output differs from CPU replay".into());
        }

        // Force a two-step orbit cycle whose branches differ. The old
        // repeated-branch correction cannot detect it; the rolling anchor
        // must escape by doubling the point at the second step.
        let initial = r.states(target, 44, threads as usize * BATCH)[0];
        let (p, p_phase) = orbit.canonical_position(r, initial);
        let p_branch = selector(p);
        let mut cycle = None;
        for k in 1..=128u32 {
            let k_big = BigUint::from(k);
            let jump = r.encode(
                r.group.scale(&r.group.generator(), &k_big),
                k_big,
                BigUint::zero(),
            );
            let t = orbit.phase_table(r, &[jump])?[p_phase as usize];
            let next = r.encode(
                r.group.plus(&r.point(p), &r.point(t)),
                (integer(p.a) + integer(t.a)) % &r.c.n,
                (integer(p.b) + integer(t.b)) % &r.c.n,
            );
            let (q, delta) = orbit.canonical_position(r, next);
            if selector(q) != p_branch
                && CubicOrbit::fingerprint(q.x) != CubicOrbit::fingerprint(p.x)
            {
                cycle = Some((q, orbit.compose(p_phase, delta), t));
                break;
            }
        }
        let (q, q_phase, first_jump) = cycle.ok_or("cannot construct CUDA orbit cycle test")?;
        let physical_p = orbit.normalize(r, p, p_phase);
        let physical_q = orbit.normalize(r, q, q_phase);
        let a = (integer(physical_p.a) + &r.c.n - integer(physical_q.a)) % &r.c.n;
        let b = (integer(physical_p.b) + &r.c.n - integer(physical_q.b)) % &r.c.n;
        let reverse = r.encode(
            r.group.plus(
                &r.group.scale(&r.group.generator(), &a),
                &r.group.scale(target, &b),
            ),
            a,
            b,
        );
        let reverse_jump = orbit.phase_table(r, &[reverse])?[q_phase as usize];
        let second_point = r.group.plus(&r.point(q), &r.point(reverse_jump));
        if second_point != r.point(p) {
            return Err("CUDA orbit cycle fixture does not return to its anchor".into());
        }
        let mut cycle_table = vec![Walk::default(); orbit.phase_count() as usize * 64];
        cycle_table[p_phase as usize * 64 + p_branch] = first_jump;
        cycle_table[q_phase as usize * 64 + selector(q)] = reverse_jump;
        let cycle_table = self.stream.clone_htod(&cycle_table)?;
        let mut cycle_states = self.initial_states(r, target, 44, threads, &params)?;
        let mut cycle_tags = self.stream.alloc_zeros::<u32>(threads as usize * BATCH)?;
        self.canonicalize_initial(&mut cycle_states, &mut cycle_tags, &params, threads, orbit)?;
        self.stream.memcpy_htod(&[0u32], &mut count)?;
        self.stream.memcpy_htod(&[0u32], &mut overflow)?;
        // SAFETY: at most two outputs per one of 128*8 lanes fit 2048 slots.
        unsafe {
            self.stream
                .launch_builder(if orbit.negation_only() {
                    &self.negation_walk
                } else {
                    &self.cubic_walk
                })
                .arg(&mut cycle_states)
                .arg(&mut prefix)
                .arg(&mut cycle_tags)
                .arg(&cycle_table)
                .arg(&params)
                .arg(&mut output)
                .arg(&mut output_phases)
                .arg(&mut count)
                .arg(&mut overflow)
                .arg(&2048u32)
                .arg(&threads)
                .arg(&2u32)
                .arg(&u32::MAX)
                .arg(&orbit.beta_mont)
                .launch(LaunchConfig {
                    grid_dim: (threads.div_ceil(128), 1, 1),
                    block_dim: (128, 1, 1),
                    shared_mem_bytes: 0,
                })?;
        }
        let doubled = r.encode(
            r.group.plus(&r.point(q), &r.point(q)),
            (integer(q.a) * 2u32) % &r.c.n,
            (integer(q.b) * 2u32) % &r.c.n,
        );
        let (escaped, delta) = orbit.canonical_position(r, doubled);
        let escaped_phase = orbit.compose(q_phase, delta);
        let expected_words = [escaped.x.0, escaped.y.0, escaped.a.0, escaped.b.0].concat();
        let actual_words = self.stream.clone_dtoh(&cycle_states)?;
        let actual_tags = self.stream.clone_dtoh(&cycle_tags)?;
        if self.stream.clone_dtoh(&overflow)?[0] != 0
            || (0..12).any(|j| actual_words[j * threads as usize] != expected_words[j])
            || actual_tags[0] != CubicOrbit::tag(escaped, escaped_phase)
        {
            return Err("CUDA orbit changing-branch cycle escape failed".into());
        }
        Ok(())
    }
    /// Loads an opt4 x2 kernel ("l2_walk_x2..." or "l2_walk_negation_orbit_x2...").
    fn x2_function(&self, name: &str) -> Result<CudaFunction> {
        let module = self.x2_module.get_or_init(|| {
            let ptx = x2_kernels()?;
            self.context
                .load_module((*ptx).clone())
                .map_err(|e| e.to_string())
        });
        match module {
            Ok(m) => Ok(m.load_function(name)?),
            Err(e) => Err(format!("x2 kernels unavailable: {e}").into()),
        }
    }
    /// Runs the one-walk kernel and one x2 variant from identical inputs and
    /// requires bit-identical final states and phase tags, equal DP counts and
    /// overflow flags, and identical sorted (record, phase) multisets.
    #[allow(clippy::too_many_arguments)]
    #[cfg(test)]
    fn check_x2_one(
        &self,
        r: &Reference,
        target: &Point,
        negation: bool,
        threads: u32,
        iterations: u32,
        exceptional: bool,
        suffix: &str,
    ) -> Result<(usize, u32)> {
        let n_states = threads as usize * BATCH;
        let mut states = r.states(target, 43, n_states);
        let base_table = r.table(target, 42);
        let orbit = negation.then(|| CubicOrbit::new_negation(r));
        let table = match &orbit {
            Some(o) => o.phase_table(r, &base_table)?,
            None => base_table.clone(),
        };
        if exceptional {
            // Equal-x jump (doubling path) and the identity, as in check_l2_equivalence.
            states[0] = table[selector(states[0])];
            states[3] = Walk::default();
            states[n_states - 1] = Walk::default();
        }
        let mut phases = vec![0u32; n_states];
        if let Some(o) = &orbit {
            for (w, tag) in states.iter_mut().zip(&mut phases) {
                let (canonical, phase) = o.canonical_position(r, *w);
                *w = canonical;
                *tag = CubicOrbit::tag(*w, phase);
            }
        }
        let input = soa(&states, threads as usize);
        let params = self.stream.clone_htod(&[r.params])?;
        let table = self.stream.clone_htod(&table)?;
        let beta = U::default();
        let mask = 3u32;
        let mut results = Vec::new();
        for (x2, capacity) in [
            (false, 1usize << 20),
            (true, 1usize << 20),
            (false, 8),
            (true, 8),
        ] {
            let mut st = self.stream.clone_htod(&input)?;
            let mut ph = self.stream.clone_htod(&phases)?;
            let mut prefix = self.stream.alloc_zeros::<u32>(n_states * 3)?;
            let mut output = self.stream.alloc_zeros::<Walk>(capacity)?;
            let mut output_phases = self.stream.alloc_zeros::<u32>(capacity)?;
            let mut count = self.stream.alloc_zeros::<u32>(1)?;
            let mut overflow = self.stream.alloc_zeros::<u32>(1)?;
            let cap32 = capacity as u32;
            let x2_fn;
            let kernel = if x2 {
                x2_fn = self.x2_function(&format!(
                    "l2_walk{}_x2{suffix}",
                    if negation { "_negation_orbit" } else { "" }
                ))?;
                &x2_fn
            } else if negation {
                &self.negation_walk
            } else {
                &self.walk
            };
            let cfg = if x2 {
                x2_launch(threads)
            } else {
                LaunchConfig {
                    grid_dim: (threads.div_ceil(128), 1, 1),
                    block_dim: (128, 1, 1),
                    shared_mem_bytes: 0,
                }
            };
            // SAFETY: identical buffers to the production launches; capacity
            // bounds the record and phase outputs.
            unsafe {
                let mut b = self.stream.launch_builder(kernel);
                b.arg(&mut st).arg(&mut prefix);
                if negation {
                    b.arg(&mut ph);
                }
                b.arg(&table).arg(&params).arg(&mut output);
                if negation {
                    b.arg(&mut output_phases);
                }
                b.arg(&mut count)
                    .arg(&mut overflow)
                    .arg(&cap32)
                    .arg(&threads)
                    .arg(&iterations)
                    .arg(&mask);
                if negation {
                    b.arg(&beta);
                }
                b.launch(cfg)?;
            }
            let n = self.stream.clone_dtoh(&count)?[0] as usize;
            let of = self.stream.clone_dtoh(&overflow)?[0];
            let mut recs: Vec<(Walk, u32)> = Vec::new();
            if n <= capacity {
                let o = self.stream.clone_dtoh(&output.slice(..n))?;
                let p = self.stream.clone_dtoh(&output_phases.slice(..n))?;
                recs = o.into_iter().zip(p).collect();
                recs.sort_unstable();
            }
            results.push((
                self.stream.clone_dtoh(&st)?,
                if negation {
                    self.stream.clone_dtoh(&ph)?
                } else {
                    Vec::new()
                },
                n,
                of,
                recs,
            ));
        }
        for pair in [(0usize, 1usize), (2, 3)] {
            let (a, b) = (&results[pair.0], &results[pair.1]);
            if a.0 != b.0 || a.1 != b.1 || a.2 != b.2 || a.3 != b.3 || a.4 != b.4 {
                return Err(format!(
                    "x2{suffix} differs from one-walk: negation={negation} threads={threads} exceptional={exceptional} capacity_case={} states_eq={} phases_eq={} count {} vs {} overflow {} vs {} records_eq={}",
                    pair.0 / 2, a.0 == b.0, a.1 == b.1, a.2, b.2, a.3, b.3, a.4 == b.4
                )
                .into());
            }
        }
        if results[0].0 == input || results[0].2 == 0 || results[2].3 != 1 {
            return Err("x2 check did not exercise stepping, DPs and overflow".into());
        }
        // Escape corrections are counted on the CPU side by phase-tag resets is
        // not observable here; the DP count proves the walks advanced.
        Ok((results[0].2, results[2].3))
    }
    fn check_l2_equivalence(&self, r: &Reference, target: &Point) -> Result<()> {
        // The cooperative variant needs full blocks at every barrier. The
        // ordinary variant retains its partial-block guard test.
        let threads = if self.block_inv { 256usize } else { 129usize };
        let params = self.stream.clone_htod(&[r.params])?;
        for exceptional in [false, true] {
            let mut states = r.states(target, 43, threads * BATCH);
            let mut table = r.table(target, 42);
            if exceptional {
                let high = &r.c.n - 1u32;
                let jump = r.encode(
                    r.group.plus(
                        &r.group.scale(&r.group.generator(), &high),
                        &r.group.scale(target, &high),
                    ),
                    high.clone(),
                    high,
                );
                table.fill(jump);
                states[0] = jump;
                states[1] = r.encode(
                    r.group.scale(&r.point(jump), &(&r.c.n - 1u32)),
                    BigUint::one(),
                    BigUint::one(),
                );
                states[2] = Walk::default();
            }
            let input = soa(&states, threads);
            let mut expected = Vec::new();
            for _ in 0..3 {
                for state in &mut states {
                    let jump = table[selector(*state)];
                    *state = r.encode(
                        r.group.plus(&r.point(*state), &r.point(jump)),
                        (integer(state.a) + integer(jump.a)) % &r.c.n,
                        (integer(state.b) + integer(jump.b)) % &r.c.n,
                    );
                    if state.x != U::default() || state.y != U::default() {
                        expected.push(*state);
                    }
                }
            }
            expected.sort_unstable();
            let final_states = soa(&states, threads);
            let table = self.stream.clone_htod(&table)?;
            for legacy in [false, true] {
                for capacity in [4096usize, 8] {
                    let mut states = self.stream.clone_htod(&input)?;
                    let mut prefix = self.stream.alloc_zeros::<u32>(threads * BATCH * 3)?;
                    let sentinel = Walk {
                        x: U([123, 456, 789]),
                        ..Walk::default()
                    };
                    let mut output = self.stream.clone_htod(&vec![sentinel; capacity + 1])?;
                    let mut count = self.stream.alloc_zeros::<u32>(1)?;
                    let mut overflow = self.stream.alloc_zeros::<u32>(1)?;
                    let kernel = if legacy {
                        &self.legacy_walk
                    } else {
                        &self.walk
                    };
                    let launch = LaunchConfig {
                        grid_dim: ((threads as u32).div_ceil(128), 1, 1),
                        block_dim: (128, 1, 1),
                        shared_mem_bytes: 0,
                    };
                    // SAFETY: each launch receives the same threads*8-state SoA,
                    // 64-entry table and initialized counters; one guard record
                    // follows the output capacity. Each prefix scratch element belongs to one thread.
                    unsafe {
                        let mut builder = self.stream.launch_builder(kernel);
                        builder.arg(&mut states);
                        if !legacy {
                            builder.arg(&mut prefix);
                        }
                        builder
                            .arg(&table)
                            .arg(&params)
                            .arg(&mut output)
                            .arg(&mut count)
                            .arg(&mut overflow)
                            .arg(&(capacity as u32))
                            .arg(&(threads as u32))
                            .arg(&3u32)
                            .arg(&0u32)
                            .launch(launch)?;
                    }
                    let n = self.stream.clone_dtoh(&count)?[0] as usize;
                    let overflow = self.stream.clone_dtoh(&overflow)?[0];
                    let mut output = self.stream.clone_dtoh(&output)?;
                    if n != expected.len()
                        || overflow != u32::from(n > capacity)
                        || output[capacity] != sentinel
                        || self.stream.clone_dtoh(&states)? != final_states
                    {
                        return Err(format!("CUDA L2/legacy state or overflow mismatch: legacy={legacy}, exceptional={exceptional}, capacity={capacity}").into());
                    }
                    if n <= capacity {
                        output.truncate(n);
                        output.sort_unstable();
                        if output != expected {
                            return Err(
                                "CUDA L2/legacy records differ from independent CPU replay".into(),
                            );
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

fn arithmetic_vectors(r: &Reference, n: usize) -> (Vec<U>, Vec<U>, Vec<U>) {
    let mut rng = SplitMix64::new(0x4090);
    let mut values = vec![
        BigUint::zero(),
        BigUint::one(),
        BigUint::from(2u32),
        &r.c.p - 1u32,
        &r.c.p - 2u32,
        &r.c.p / 2u32,
    ];
    values.extend((0..n).map(|_| random(&mut rng) % &r.c.p));
    let mut a = Vec::new();
    let mut b = Vec::new();
    let mut expected = Vec::new();
    for (i, x) in values.iter().enumerate() {
        for y in [&values[(i * 7 + 3) % values.len()], &values[3]] {
            a.push(r.mont(x));
            b.push(r.mont(y));
            expected.extend([
                r.mont(&(x * y % &r.c.p)),
                r.mont(&((x + y) % &r.c.p)),
                r.mont(&((x + &r.c.p - y) % &r.c.p)),
                r.mont(&x.modinv(&r.c.p).unwrap_or_default()),
            ]);
        }
    }
    (a, b, expected)
}
pub(crate) fn selector(w: Walk) -> usize {
    let x = u64::from(w.x.0[0]) | (u64::from(w.x.0[1]) << 32);
    let y = u64::from(w.y.0[0]) | (u64::from(w.y.0[1]) << 32);
    ((x ^ (u64::from(w.x.0[2]) << 17) ^ y.rotate_left(31)).wrapping_mul(0x9e3779b97f4a7c15) >> 58)
        as usize
}
fn batch_vectors(r: &Reference, target: &Point) -> (Vec<Walk>, Vec<Walk>, Vec<Walk>) {
    let mut table = r.table(target, 42);
    let mut w = r.states(target, 43, BATCH);
    // Force scalar carry and reduction, including BN-96's order just above
    // 2^95: ordinary random coefficients rarely exercise its 97th carry bit.
    let high = &r.c.n - 1u32;
    table[0] = r.encode(
        r.group.plus(
            &r.group.scale(&r.group.generator(), &high),
            &r.group.scale(target, &high),
        ),
        high.clone(),
        high,
    );
    // Force doubling, inverse-point cancellation, and identity-input handling.
    w[0] = table[0];
    table[selector(w[0])] = w[0];
    let neg = r.encode(
        r.group.scale(&r.point(w[0]), &(&r.c.n - 1u32)),
        (&r.c.n - integer(w[0].a)) % &r.c.n,
        (&r.c.n - integer(w[0].b)) % &r.c.n,
    );
    w[1] = neg;
    w[2] = Walk::default();
    // Use one repeated entry: all branches exercise the same complete addition.
    table.fill(w[0]);
    let expected = w
        .iter()
        .map(|&s| {
            let t = table[selector(s)];
            r.encode(
                r.group.plus(&r.point(s), &r.point(t)),
                (integer(s.a) + integer(t.a)) % &r.c.n,
                (integer(s.b) + integer(t.b)) % &r.c.n,
            )
        })
        .collect();
    (w, table, expected)
}

extern "C" {
    fn host_mont_diff(a: *const U, b: *const U, out: *mut U, params: *const Params, n: u32);
}
const MONT_DIFF_STRIDE: usize = 12;
fn u128_of(n: &BigUint) -> u128 {
    n.to_u64_digits()
        .iter()
        .rev()
        .fold(0u128, |acc, &d| (acc << 64) | d as u128)
}
fn u_of(v: u128) -> U {
    U([v as u32, (v >> 32) as u32, (v >> 64) as u32])
}
fn v_of(u: U) -> u128 {
    u.0[0] as u128 | (u.0[1] as u128) << 32 | (u.0[2] as u128) << 64
}
/// Edge cases (0, 1, p-1, R mod p, R^2 mod p, limb-boundary and near-2^96
/// values) crossed with each other, then uniformly random and high-bit-dense
/// random operands below p.
pub(crate) fn mont_diff_vectors(r: &Reference, pairs: usize, seed: u64) -> (Vec<U>, Vec<U>) {
    let p = u128_of(&r.c.p);
    let rm = (1u128 << 96) % p;
    let r2 = u128_of(&(BigUint::from(rm) * BigUint::from(rm) % &r.c.p));
    let mut edge: Vec<u128> = vec![
        0,
        1,
        2,
        3,
        p - 1,
        p - 2,
        p / 2,
        p / 2 + 1,
        rm,
        r2,
        p - rm,
        v_of(r.params.one),
        v_of(r.params.r2),
    ];
    for k in [31u32, 32, 33, 63, 64, 65, 94, 95] {
        edge.push((1u128 << k) % p);
        edge.push(((1u128 << k) - 1) % p);
    }
    edge.push(((1u128 << 96) - 1) % p);
    edge.push(0xffff_ffff_0000_0000_ffff_ffffu128 % p);
    edge.push(0x0000_0000_ffff_ffff_0000_0000u128 % p);
    let mut a = Vec::with_capacity(pairs + edge.len() * edge.len());
    let mut b = Vec::with_capacity(a.capacity());
    for &x in &edge {
        for &y in &edge {
            a.push(u_of(x));
            b.push(u_of(y));
        }
    }
    let mut rng = SplitMix64::new(seed);
    let next = |rng: &mut SplitMix64, i: usize| -> u128 {
        let v = ((rng.next_u64() as u128) << 64) | rng.next_u64() as u128;
        match i % 4 {
            // top limbs forced to all-ones before reduction: near p / 2^96
            1 => (v | (0xffff_ffffu128 << 64) | (0xffff_ff00u128 << 32)) % p,
            2 => p - 1 - (v & 0xffff) % p.min(1 << 16),
            _ => v % p,
        }
    };
    for i in 0..pairs {
        let x = next(&mut rng, i);
        // every eighth pair has a == b (x+x, x-x paths)
        let y = if i % 8 == 7 {
            x
        } else {
            next(&mut rng, i / 3 + 1)
        };
        a.push(u_of(x));
        b.push(u_of(y));
    }
    (a, b)
}
/// Differential test of the production Montgomery mul()/sqr() (PTX on the
/// device, portable squaring on the CPU) against the original reference
/// multiply, for every 96-bit kernel curve; a prefix is also checked against
/// big integers. Returns per-curve counts; Err on any mismatch.
pub fn mont_diff_check(
    device: Option<usize>,
    pairs: usize,
    seed: u64,
) -> Result<serde_json::Value> {
    let mut report = Vec::new();
    let gpu = match device {
        Some(d) => {
            let context = CudaContext::new(d)?;
            let module = context.load_module((*compiled_kernels()?).clone())?;
            let f = module.load_function("mont_diff")?;
            Some((context.default_stream(), f, context))
        }
        None => None,
    };
    let mut failures = 0usize;
    for id in CURVES {
        let r = Reference::new(id)?;
        let (a, b) = mont_diff_vectors(&r, pairs, seed ^ id as u64);
        let n = a.len();
        let mut host = vec![U::default(); MONT_DIFF_STRIDE * n];
        // SAFETY: n inputs each, 4*n outputs, repr(C) ABI shared with the kernel.
        unsafe {
            host_mont_diff(
                a.as_ptr(),
                b.as_ptr(),
                host.as_mut_ptr(),
                &r.params,
                n as u32,
            )
        };
        let mut cpu_bad = 0usize;
        for h in host.as_chunks::<MONT_DIFF_STRIDE>().0 {
            if (0..MONT_DIFF_STRIDE).step_by(2).any(|k| h[k] != h[k + 1]) {
                cpu_bad += 1;
            }
        }
        let mut big_bad = 0usize;
        let big = n.min(20000);
        for i in 0..big {
            let x = r.normal(a[i]);
            let y = r.normal(b[i]);
            let h = &host[MONT_DIFF_STRIDE * i..];
            let (xi, yi) = (integer(a[i]), integer(b[i]));
            if h[1] != r.mont(&(&x * &y % &r.c.p))
                || h[3] != r.mont(&(&x * &x % &r.c.p))
                || h[5] != limbs(&((&xi + &yi) % &r.c.p))
                || h[7] != limbs(&((&xi + &r.c.p - &yi) % &r.c.p))
            {
                big_bad += 1;
            }
        }
        let mut gpu_bad: Option<usize> = None;
        if let Some((stream, f, _)) = &gpu {
            let da = stream.clone_htod(&a)?;
            let db = stream.clone_htod(&b)?;
            let params = stream.clone_htod(&[r.params])?;
            let mut out = stream.alloc_zeros::<U>(MONT_DIFF_STRIDE * n)?;
            // SAFETY: buffers/types match mont_diff's ABI; output is 4*n elements.
            unsafe {
                stream
                    .launch_builder(f)
                    .arg(&da)
                    .arg(&db)
                    .arg(&mut out)
                    .arg(&params)
                    .arg(&(n as u32))
                    .launch(LaunchConfig {
                        grid_dim: ((n as u32).div_ceil(128), 1, 1),
                        block_dim: (128, 1, 1),
                        shared_mem_bytes: 0,
                    })?;
            }
            let dev = stream.clone_dtoh(&out)?;
            // GPU mul (PTX) and sqr (PTX) must equal the host reference; the
            // GPU-compiled reference must too.
            // (all twelve slots must equal the host reference of their pair).
            gpu_bad = Some(
                dev.as_chunks::<MONT_DIFF_STRIDE>()
                    .0
                    .iter()
                    .zip(host.as_chunks::<MONT_DIFF_STRIDE>().0.iter())
                    .filter(|(d, h)| (0..MONT_DIFF_STRIDE).any(|k| d[k] != h[k | 1]))
                    .count(),
            );
        }
        failures += cpu_bad + big_bad + gpu_bad.unwrap_or(0);
        report.push(serde_json::json!({"curve":id.as_str(),"p_bits":r.c.p.bits(),"pairs":n,"cpu_mismatches":cpu_bad,"bigint_checked":big,"bigint_mismatches":big_bad,"gpu_mismatches":gpu_bad}));
    }
    let v = serde_json::json!({"seed":seed,"failures":failures,"curves":report});
    if failures != 0 {
        return Err(format!("Montgomery differential test failed: {v}").into());
    }
    Ok(v)
}
/// opt4 x2 self-test: register/local usage of every variant plus a
/// bit-for-bit comparison against the one-walk kernels on all curves.
#[cfg(test)]
pub fn x2_check(device: usize) -> Result<serde_json::Value> {
    let d = Device::new(device)?;
    let mut usage = serde_json::Map::new();
    let mut put = |name: &str, f: &CudaFunction| -> Result<()> {
        usage.insert(
            name.into(),
            serde_json::json!({"registers":f.num_regs()?,"local_bytes":f.local_size_bytes()?}),
        );
        Ok(())
    };
    put("l2_walk", &d.walk)?;
    put("l2_walk_negation_orbit", &d.negation_walk)?;
    for s in X2_VARIANTS {
        for k in ["l2_walk", "l2_walk_negation_orbit"] {
            let name = format!("{k}_x2{s}");
            let f = d.x2_function(&name)?;
            put(&name, &f)?;
        }
    }
    let mut checks = Vec::new();
    for id in CURVES {
        let r = Reference::new(id)?;
        let target = r
            .group
            .scale(&r.group.generator(), &BigUint::from(1234567u32));
        let negs: &[bool] = if matches!(id, CurveId::Ecdlp80 | CurveId::Ecdlp96) {
            &[false, true]
        } else {
            &[false]
        };
        for &neg in negs {
            for threads in [129u32, 4096] {
                for exceptional in [false, true] {
                    for s in X2_VARIANTS {
                        let (dps, _) =
                            d.check_x2_one(&r, &target, neg, threads, 16, exceptional, s)?;
                        checks.push(serde_json::json!({"curve":id.as_str(),"negation":neg,"threads":threads,"exceptional":exceptional,"variant":format!("x2{s}"),"dps":dps}));
                    }
                }
            }
        }
    }
    Ok(serde_json::json!({"usage":usage,"passed":checks.len(),"checks":checks}))
}
pub fn diagnose(device: usize) -> Result<()> {
    prewarm(&[device])?;
    let d = Device::new(device)?;
    println!(
        "{}",
        serde_json::json!({"device":device,"name":d.context.name()?,"kernel":"cuda-mont96-v2-l2","registers_per_thread":d.walk.num_regs()?,"local_bytes_per_thread":d.walk.local_size_bytes()?,"cubic_orbit_registers_per_thread":d.cubic_walk.num_regs()?,"cubic_orbit_local_bytes_per_thread":d.cubic_walk.local_size_bytes()?,"negation_orbit_registers_per_thread":d.negation_walk.num_regs()?,"negation_orbit_local_bytes_per_thread":d.negation_walk.local_size_bytes()?,"prefix_bytes_per_state":12,"ptx_version":d.walk.ptx_version()?,"binary_architecture":d.walk.binary_version()?,"curves":CURVES.map(|c|c.as_str())})
    );
    for id in CURVES {
        let selected = if id == CurveId::Ecdlp96
            && std::env::var("ECDLP_CUDA_P96_SPECIAL").as_deref() == Ok("1")
        {
            let selected = Device::new_variant(device, true)?;
            eprintln!(
                "ECDLP-96 specialized kernels: L2 {} registers/{} local bytes, arithmetic {} registers, batch {} registers, initialization {} registers",
                selected.walk.num_regs()?,
                selected.walk.local_size_bytes()?,
                selected.arithmetic.num_regs()?,
                selected.batch_test.num_regs()?,
                selected.initialize.num_regs()?,
            );
            selected
        } else {
            d.clone()
        };
        let r = Reference::new(id)?;
        let target = r
            .group
            .scale(&r.group.generator(), &BigUint::from(1234567u32));
        selected.check(&r, &target)?;
        selected.check_initial_dimensions(&r, &target)?;
        selected.check_l2_equivalence(&r, &target)?;
        if id == CurveId::Bn96 {
            selected.check_orbit(&r, &target, &CubicOrbit::new(&r)?)?;
        }
        if matches!(id, CurveId::Ecdlp64 | CurveId::Ecdlp80 | CurveId::Ecdlp96) {
            selected.check_orbit(&r, &target, &CubicOrbit::new_negation(&r))?;
        }
        eprintln!(
            "{}: hardware arithmetic, initial-state dimensions and batch self-test passed",
            id.as_str()
        );
    }
    let resident = Arc::downgrade(&d);
    drop(d);
    // Exercise producer-thread turnover and two independent job buffers on the
    // retained session. Target-specific checks are never replaced by residency.
    std::thread::spawn(move || -> std::result::Result<(), String> {
        (|| -> Result<()> {
            let d = Device::new(device)?;
            let old = resident
                .upgrade()
                .ok_or("CUDA session did not remain resident")?;
            if !Arc::ptr_eq(&d, &old) {
                return Err("CUDA session was rebuilt on thread turnover".into());
            }
            let mut jobs = Vec::new();
            for id in [CurveId::Ecdlp36, CurveId::Ss52, CurveId::Bn96] {
                let r = Reference::new(id)?;
                let target = r
                    .group
                    .scale(&r.group.generator(), &BigUint::from(987654321u32));
                let job = ClusterDevice::new(&r, &target, 42, 43, device, 128, 8)?;
                let states = r.states(&target, 43, 128 * BATCH);
                let table = r.table(&target, 42);
                jobs.push((job, r, states, table));
            }
            for _ in 0..3 {
                for (job, r, states, table) in &mut jobs {
                    check_initial_batch(job, r, states, table)?;
                }
            }
            Ok(())
        })()
        .map_err(|e| e.to_string())
    })
    .join()
    .map_err(|_| "CUDA residency self-test thread panicked")?
    .map_err(|e| format!("CUDA residency self-test: {e}"))?;
    eprintln!("CUDA session reuse, thread turnover and independent assignment buffers passed");
    Ok(())
}

pub struct Options<'a> {
    pub device: usize,
    pub gpu_threads: u32,
    pub legacy_kernel: bool,
    pub cubic_orbit: bool,
    pub negation_orbit: bool,
    pub walk_nonce: Option<u64>,
    pub dp_bits: u32,
    pub seed: u64,
    pub seconds: u64,
    pub max_points: usize,
    pub checkpoint: Option<&'a Path>,
}
pub struct Stats {
    pub scalar: Option<BigUint>,
    pub ops: u64,
    pub dps: usize,
    pub compute_ms: u64,
    pub setup_ms: u64,
    pub search_ms: u64,
    pub search_ops: u64,
    pub reason: &'static str,
}
#[derive(Clone, Serialize, Deserialize)]
struct Snapshot {
    schema: String,
    curve: String,
    target: String,
    seed: u64,
    dp_bits: u32,
    ops: u64,
    compute_ms: u64,
    entries: Vec<Walk>,
}
#[derive(Serialize, Deserialize)]
struct Envelope {
    snapshot: Snapshot,
    sha256: String,
}
type Points = HashMap<(U, U), Walk>;

fn checkpoint_opposite_collision(
    points: &Points,
    reference: &Reference,
    target: &Point,
) -> Option<BigUint> {
    points.iter().find_map(|(&(x, y), &walk)| {
        let opposite_y = reference.negative_y(y);
        (y < opposite_y)
            .then(|| points.get(&(x, opposite_y)).copied())
            .flatten()
            .and_then(|other| reference.recover_opposite(target, walk, other))
    })
}

/// Preserve a capped search by moving to a stricter DP mask between attempts.
/// This is checkpoint maintenance only; a fresh solve must still recover and
/// verify the original daily scalar before any proof is produced.
pub fn rebase_checkpoint(source: &Path, out: &Path, new_dp_bits: u32) -> Result<serde_json::Value> {
    if out.exists() || source == out {
        return Err("output must be a new path distinct from the source".into());
    }
    let _source_lock = crate::runtime::lock_checkpoint(Some(source))?;
    let _output_lock = crate::runtime::lock_checkpoint(Some(out))?;
    if fs::metadata(source)?.len() > 1024 * 1024 * 1024 {
        return Err("CUDA checkpoint exceeds 1 GiB".into());
    }
    let mut envelope: Envelope = serde_json::from_reader(BufReader::new(File::open(source)?))?;
    let old_sha256 = hex::encode(Sha256::digest(serde_json::to_vec(&envelope.snapshot)?));
    if old_sha256 != envelope.sha256 {
        return Err("CUDA checkpoint checksum mismatch".into());
    }
    let snapshot = &mut envelope.snapshot;
    if snapshot.schema != SCHEMA || snapshot.curve != CurveId::Ecdlp96.as_str() {
        return Err("CUDA rebase requires an ecdlp-96 checkpoint".into());
    }
    if !(snapshot.dp_bits < new_dp_bits && new_dp_bits <= 30) {
        return Err("new dp-bits must exceed the source and be at most 30".into());
    }
    if snapshot.entries.len() > 4_000_000 {
        return Err("CUDA checkpoint exceeds the native point limit".into());
    }
    let reference = Reference::new(CurveId::Ecdlp96)?;
    let target = reference.group.decode(&hex::decode(&snapshot.target)?)?;
    reference.group.validate(&target)?;
    let source_count = snapshot.entries.len();
    let old_dp_bits = snapshot.dp_bits;
    let old_mask = (1u32 << old_dp_bits) - 1;
    let new_mask = (1u32 << new_dp_bits) - 1;
    let mut seen = HashSet::with_capacity(source_count);
    for (index, entry) in snapshot.entries.iter().enumerate() {
        if !reference.valid(*entry) || entry.x.0[0] & old_mask != 0 {
            return Err(format!("invalid CUDA checkpoint record at index {index}").into());
        }
        if !seen.insert((entry.x, entry.y)) {
            return Err(format!("duplicate CUDA checkpoint record at index {index}").into());
        }
    }
    snapshot
        .entries
        .retain(|entry| entry.x.0[0] & new_mask == 0);
    if snapshot.entries.is_empty() {
        return Err("stronger distinguished-point mask retained no points".into());
    }
    snapshot.dp_bits = new_dp_bits;
    let retained = snapshot.entries.len();
    let ops = snapshot.ops;
    let compute_ms = snapshot.compute_ms;
    let new_sha256 = hex::encode(Sha256::digest(serde_json::to_vec(snapshot)?));
    save(out, envelope.snapshot)?;
    Ok(
        serde_json::json!({"source":source,"out":out,"source_sha256":old_sha256,"sha256":new_sha256,
        "old_dp_bits":old_dp_bits,"dp_bits":new_dp_bits,
        "source_entries":source_count,"retained_entries":retained,
        "ops":ops,"compute_ms":compute_ms}),
    )
}

fn save(path: &Path, snapshot: Snapshot) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let tmp = crate::runtime::sidecar(path, ".cuda.tmp");
    let mut file = File::create(&tmp)?;
    // Match Envelope's JSON field order exactly. Hash only the snapshot bytes
    // while writing them, avoiding a second serialization and a large Vec.
    struct Hashed<'a> {
        output: &'a mut File,
        digest: &'a mut Sha256,
    }
    impl Write for Hashed<'_> {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let written = self.output.write(bytes)?;
            self.digest.update(&bytes[..written]);
            Ok(written)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.output.flush()
        }
    }
    file.write_all(b"{\"snapshot\":")?;
    let mut digest = Sha256::new();
    {
        let mut writer = BufWriter::with_capacity(
            1 << 20,
            Hashed {
                output: &mut file,
                digest: &mut digest,
            },
        );
        serde_json::to_writer(&mut writer, &snapshot)?;
        writer.flush()?;
    }
    file.write_all(b",\"sha256\":\"")?;
    file.write_all(hex::encode(digest.finalize()).as_bytes())?;
    file.write_all(b"\"}")?;
    file.sync_all()?;
    drop(file);
    // A scanner or another reader on Windows can temporarily deny replacing
    // the published checkpoint. The fully synced sidecar remains a valid,
    // recoverable snapshot even if the destination stays locked.
    for attempt in 0..=20 {
        match fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(error)
                if path.is_file()
                    && (error.kind() == io::ErrorKind::PermissionDenied
                        || matches!(error.raw_os_error(), Some(32 | 33))) =>
            {
                if attempt == 20 {
                    eprintln!(
                        "CUDA checkpoint replacement blocked; preserving synced sidecar {} for recovery: {error}",
                        tmp.display()
                    );
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(100));
            }
            Err(error) => return Err(error.into()),
        }
    }
    unreachable!("checkpoint rename loop always returns")
}

struct CheckpointWriter(Option<JoinHandle<std::result::Result<(), String>>>);

impl CheckpointWriter {
    fn is_finished(&self) -> bool {
        self.0.as_ref().is_some_and(JoinHandle::is_finished)
    }
}

impl Drop for CheckpointWriter {
    fn drop(&mut self) {
        // A device or I/O error may leave the search loop through `?`.
        // Keep the checkpoint lock held until its writer has stopped.
        if let Some(writer) = self.0.take() {
            let _ = writer.join();
        }
    }
}

fn start_checkpoint(path: &Path, snapshot: Snapshot) -> CheckpointWriter {
    let path = path.to_path_buf();
    CheckpointWriter(Some(thread::spawn(move || {
        save(&path, snapshot).map_err(|error| error.to_string())
    })))
}

fn finish_checkpoint(mut writer: CheckpointWriter) -> Result<()> {
    writer
        .0
        .take()
        .expect("checkpoint writer exists")
        .join()
        .map_err(|_| "CUDA checkpoint writer panicked")?
        .map_err(Into::into)
}

#[derive(Default)]
struct CheckpointFailures {
    consecutive: u32,
}

impl CheckpointFailures {
    // Join the writer before deciding whether to keep searching. A successful
    // snapshot resets the consecutive-failure budget.
    fn finish(&mut self, writer: CheckpointWriter) -> bool {
        match finish_checkpoint(writer) {
            Ok(()) => {
                self.consecutive = 0;
                false
            }
            Err(error) => {
                self.consecutive = self.consecutive.saturating_add(1);
                eprintln!(
                    "CUDA checkpoint failed ({}/{MAX_CHECKPOINT_FAILURES}): {error}",
                    self.consecutive
                );
                self.consecutive >= MAX_CHECKPOINT_FAILURES
            }
        }
    }
}
fn load(
    path: &Path,
    id: CurveId,
    r: &Reference,
    target: &Point,
    o: &Options<'_>,
    orbit: Option<&CubicOrbit>,
) -> Result<(Points, u64, u64)> {
    let primary = load_single(path, id, r, target, o, orbit);
    let tmp = crate::runtime::sidecar(path, ".cuda.tmp");
    if !tmp.is_file() {
        return primary;
    }
    let sidecar = load_single(&tmp, id, r, target, o, orbit);
    match (primary, sidecar) {
        (Ok(stable), Ok(recovered))
            if (recovered.1, recovered.0.len(), recovered.2)
                > (stable.1, stable.0.len(), stable.2) =>
        {
            eprintln!("Recovering newer CUDA checkpoint from {}", tmp.display());
            Ok(recovered)
        }
        (Ok(stable), Ok(_)) => Ok(stable),
        (Err(error), Ok(recovered)) => {
            eprintln!(
                "Recovering CUDA checkpoint from {} after primary load failed: {error}",
                tmp.display()
            );
            Ok(recovered)
        }
        (Ok(stable), Err(error)) => {
            eprintln!(
                "Ignoring invalid CUDA checkpoint sidecar {}: {error}",
                tmp.display()
            );
            Ok(stable)
        }
        (Err(primary_error), Err(sidecar_error)) => Err(format!(
            "CUDA primary checkpoint: {primary_error}; sidecar {}: {sidecar_error}",
            tmp.display()
        )
        .into()),
    }
}
fn load_single(
    path: &Path,
    id: CurveId,
    r: &Reference,
    target: &Point,
    o: &Options<'_>,
    orbit: Option<&CubicOrbit>,
) -> Result<(Points, u64, u64)> {
    if fs::metadata(path)?.len() > 1024 * 1024 * 1024 {
        return Err("CUDA checkpoint exceeds 1 GiB".into());
    }
    let e: Envelope = serde_json::from_reader(BufReader::new(File::open(path)?))?;
    let s = e.snapshot;
    if e.sha256 != hex::encode(Sha256::digest(serde_json::to_vec(&s)?)) {
        return Err("CUDA checkpoint checksum mismatch".into());
    }
    if s.schema
        != match orbit {
            Some(orbit) if orbit.negation_only() => NEGATION_SCHEMA,
            Some(_) => CUBIC_SCHEMA,
            None => SCHEMA,
        }
        || s.curve != id.as_str()
        || s.target != hex::encode(r.group.key(target))
        || s.seed != o.seed
        || s.dp_bits != o.dp_bits
    {
        return Err("CUDA checkpoint engine, target, seed or dp-bits mismatch".into());
    }
    if s.entries.len() > o.max_points {
        return Err("CUDA checkpoint exceeds --max-points".into());
    }
    let mut map = Points::new();
    let mask = (1u32 << o.dp_bits) - 1;
    for w in s.entries {
        if !r.valid(w) {
            return Err("invalid or duplicate CUDA checkpoint record".into());
        }
        let distinguished = orbit.map_or(w.x.0[0] & mask == 0, |orbit| {
            orbit.distinguished(r, w, mask) && orbit.canonical(r, w) == w
        });
        if !distinguished || map.insert((w.x, w.y), w).is_some() {
            return Err("invalid or duplicate CUDA checkpoint record".into());
        }
    }
    Ok((map, s.ops, s.compute_ms))
}
fn soa(w: &[Walk], threads: usize) -> Vec<u32> {
    assert_eq!(w.len(), threads * BATCH);
    let mut out = vec![0; w.len() * 12];
    for (i, s) in w.iter().enumerate() {
        let words = [s.x.0, s.y.0, s.a.0, s.b.0].concat();
        for j in 0..12 {
            out[((i / threads) * 12 + j) * threads + i % threads] = words[j];
        }
    }
    out
}

pub fn solve(id: CurveId, target: &Point, o: Options<'_>) -> Result<Stats> {
    if o.walk_nonce.is_some() && o.checkpoint.is_some() {
        return Err("fixed CUDA walks cannot reuse a distinguished-point checkpoint".into());
    }
    let _checkpoint_lock = crate::runtime::lock_checkpoint(o.checkpoint)?;
    if !(128..=MAX_GPU_THREADS).contains(&o.gpu_threads)
        || !(1..=30).contains(&o.dp_bits)
        || o.max_points == 0
        || o.max_points > 4000000
        || o.seconds == 0
    {
        return Err("invalid CUDA solve limits".into());
    }
    if o.cubic_orbit && (id != CurveId::Bn96 || o.legacy_kernel) {
        return Err("cubic CUDA orbit requires BN-96 and the L2 kernel".into());
    }
    if o.negation_orbit
        && (!matches!(id, CurveId::Ecdlp64 | CurveId::Ecdlp80 | CurveId::Ecdlp96)
            || o.legacy_kernel
            || o.cubic_orbit)
    {
        return Err("negation CUDA orbit requires ECDLP-64/80/96 and the L2 kernel".into());
    }
    let start = Instant::now();
    let r = Reference::new(id)?;
    // Experimental arithmetic variant only: points, walk rule and checkpoints
    // keep the standard Montgomery representation and identity.
    let p96_special = id == CurveId::Ecdlp96
        && !o.legacy_kernel
        && std::env::var("ECDLP_CUDA_P96_SPECIAL").as_deref() == Ok("1");
    if p96_special && r.params.p != U([0xffff_ffef, u32::MAX, u32::MAX]) {
        return Err("P96 specialized CUDA arithmetic requires p=2^96-17".into());
    }
    let orbit = if o.cubic_orbit {
        Some(CubicOrbit::new(&r)?)
    } else if o.negation_orbit {
        Some(CubicOrbit::new_negation(&r))
    } else {
        None
    };
    // Strict target validation is performed by Group::target in solve and CPU
    // scalar multiplication here, before any untrusted device work.
    r.group.validate(target)?;
    let (mut points, previous_ops, previous_ms) = match o
        .checkpoint
        .filter(|p| p.exists() || crate::runtime::sidecar(p, ".cuda.tmp").is_file())
    {
        Some(p) => load(p, id, &r, target, &o, orbit.as_ref())?,
        None => (Points::new(), 0, 0),
    };
    if let Some(secret) = orbit
        .is_none()
        .then(|| checkpoint_opposite_collision(&points, &r, target))
        .flatten()
    {
        let setup_ms = start.elapsed().as_millis() as u64;
        return Ok(Stats {
            scalar: Some(secret),
            ops: previous_ops,
            dps: points.len(),
            compute_ms: previous_ms + setup_ms,
            setup_ms,
            search_ms: 0,
            search_ops: 0,
            reason: "opposite-point checkpoint collision",
        });
    }
    let d = Device::new_variant(o.device, p96_special)?;
    d.check(&r, target)?;
    if d.block_inv {
        eprintln!("Using opt-in 128-thread cooperative CUDA inversion");
    }
    if p96_special {
        d.check_l2_equivalence(&r, target)?;
    }
    if let Some(orbit) = &orbit {
        d.check_orbit(&r, target, orbit)?;
    }
    if o.legacy_kernel {
        d.check_l2_equivalence(&r, target)?;
    }
    eprintln!(
        "CUDA device {}: {}; {} kernel; CPU/device self-test passed",
        o.device,
        d.context.name()?,
        if o.legacy_kernel {
            "legacy"
        } else if p96_special {
            "L2 P96-special"
        } else {
            "L2"
        }
    );
    let x2_supported = !o.legacy_kernel && orbit.as_ref().is_none_or(CubicOrbit::negation_only);
    let x2_kernel = match x2_selection(x2_supported)? {
        Some(suffix) => {
            let name = format!(
                "l2_walk{}_x2{suffix}",
                if orbit.is_some() {
                    "_negation_orbit"
                } else {
                    ""
                }
            );
            let f = d.x2_function(&name)?;
            eprintln!(
                "opt4: {name} ({} registers, {} local bytes), {} CUDA threads for {} walk columns",
                f.num_regs()?,
                f.local_size_bytes()?,
                o.gpu_threads.div_ceil(2),
                o.gpu_threads
            );
            Some(f)
        }
        None => None,
    };
    let base_table = r.table(target, o.seed);
    let table_data = match &orbit {
        Some(orbit) => orbit.phase_table(&r, &base_table)?,
        None => base_table,
    };
    let table = d.stream.clone_htod(&table_data)?;
    let params = d.stream.clone_htod(&[r.params])?;
    let nonce = match o.walk_nonce {
        Some(nonce) => nonce,
        None => SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos() as u64,
    };
    if o.walk_nonce.is_some() {
        eprintln!("[cuda] fixed offline walk nonce: {nonce}");
    }
    let mut states = d.initial_states(&r, target, nonce, o.gpu_threads, &params)?;
    let mut phases = d
        .stream
        .alloc_zeros::<u32>(o.gpu_threads as usize * BATCH)?;
    if let Some(orbit) = &orbit {
        d.canonicalize_initial(&mut states, &mut phases, &params, o.gpu_threads, orbit)?;
    }
    let mut prefix = d
        .stream
        .alloc_zeros::<u32>(o.gpu_threads as usize * BATCH * 3)?;
    let output_capacity = search_output_capacity(o.gpu_threads, o.dp_bits);
    let output_capacity_arg = u32::try_from(output_capacity)?;
    let mut output = d.stream.alloc_zeros::<Walk>(output_capacity)?;
    let mut output_phases = d.stream.alloc_zeros::<u32>(output_capacity)?;
    let mut count = d.stream.alloc_zeros::<u32>(1)?;
    let mut overflow = d.stream.alloc_zeros::<u32>(1)?;
    let mut ops = previous_ops;
    let mut scalar = None;
    let mut reason = "time budget";
    let mut checkpoint_failures = CheckpointFailures::default();
    let mut iterations = 1u32;
    // Keep the prior launch length even when the physical output buffer is
    // larger, so capacity headroom does not increase GPU watchdog latency.
    let iteration_cap = ((CAPACITY as u64 * (1u64 << o.dp_bits))
        / (u64::from(o.gpu_threads) * BATCH as u64 * 4))
        .clamp(1, 32) as u32;
    let mut age = 0u64;
    let mut reseeds = 0u64;
    let mut reported = Instant::now();
    let mut checkpointed = Instant::now();
    let mut checkpoint_writer: Option<CheckpointWriter> = None;
    let header = |points: &Points, ops: u64| Snapshot {
        schema: match &orbit {
            Some(orbit) if orbit.negation_only() => NEGATION_SCHEMA,
            Some(_) => CUBIC_SCHEMA,
            None => SCHEMA,
        }
        .into(),
        curve: id.as_str().into(),
        target: hex::encode(r.group.key(target)),
        seed: o.seed,
        dp_bits: o.dp_bits,
        ops,
        compute_ms: previous_ms + start.elapsed().as_millis() as u64,
        entries: points.values().copied().collect(),
    };
    let setup_ms = start.elapsed().as_millis() as u64;
    let search_start = Instant::now();
    while start.elapsed() < Duration::from_secs(o.seconds) && points.len() < o.max_points {
        if checkpoint_writer
            .as_ref()
            .is_some_and(CheckpointWriter::is_finished)
        {
            // A transient failure of a periodic snapshot (for example a rename
            // blocked on Windows) must not end a healthy multi-hour search:
            // keep the in-memory points, warn, and retry at the next interval.
            // Persistent failures stop the search so the final synchronous
            // save below runs (and reports its own error) while the points are
            // still in memory, instead of searching on without resumability.
            if checkpoint_failures.finish(checkpoint_writer.take().expect("finished writer exists"))
            {
                reason = "repeated checkpoint write failures";
                break;
            }
        }
        let launched = Instant::now();
        d.stream.memcpy_htod(&[0u32], &mut count)?;
        d.stream.memcpy_htod(&[0u32], &mut overflow)?;
        let cfg = if x2_kernel.is_some() {
            x2_launch(o.gpu_threads)
        } else {
            LaunchConfig {
                grid_dim: (o.gpu_threads.div_ceil(128), 1, 1),
                block_dim: (128, 1, 1),
                shared_mem_bytes: 0,
            }
        };
        let dp_mask = (1u32 << o.dp_bits) - 1;
        // SAFETY: SoA states contain threads*8*12 words; the quotient table
        // has two or six 64-entry phases; outputs and their phase tags have capacity
        // output_capacity slots, and atomic count/overflow each have one u32.
        unsafe {
            let kernel = if let Some(f) = &x2_kernel {
                f
            } else if o.legacy_kernel {
                &d.legacy_walk
            } else if orbit.as_ref().is_some_and(CubicOrbit::negation_only) {
                &d.negation_walk
            } else if orbit.is_some() {
                &d.cubic_walk
            } else {
                &d.walk
            };
            let mut launch = d.stream.launch_builder(kernel);
            launch.arg(&mut states);
            if !o.legacy_kernel {
                launch.arg(&mut prefix);
            }
            if orbit.is_some() {
                launch.arg(&mut phases);
            }
            launch.arg(&table).arg(&params).arg(&mut output);
            if orbit.is_some() {
                launch.arg(&mut output_phases);
            }
            launch
                .arg(&mut count)
                .arg(&mut overflow)
                .arg(&output_capacity_arg)
                .arg(&o.gpu_threads)
                .arg(&iterations)
                .arg(&dp_mask);
            if let Some(orbit) = &orbit {
                launch.arg(&orbit.beta_mont);
            }
            launch.launch(cfg)?;
        }
        let n = d.stream.clone_dtoh(&count)?[0] as usize;
        if d.stream.clone_dtoh(&overflow)?[0] != 0 || n > output_capacity {
            reason = "GPU distinguished-point buffer overflow; increase --dp-bits";
            break;
        }
        ops = ops
            .checked_add(u64::from(o.gpu_threads) * BATCH as u64 * u64::from(iterations))
            .ok_or("CUDA operation count overflow")?;
        age += u64::from(iterations);
        if n > 0 {
            let records = d.stream.clone_dtoh(&output.slice(..n))?;
            let phase_tags = if orbit.is_some() {
                d.stream.clone_dtoh(&output_phases.slice(..n))?
            } else {
                vec![0; n]
            };
            for (w, phase) in records.into_iter().zip(phase_tags) {
                if !r.valid(w) || phase >= orbit.as_ref().map_or(1, CubicOrbit::phase_count) {
                    return Err("CUDA emitted invalid distinguished point; stopping".into());
                }
                let mask = (1u32 << o.dp_bits) - 1;
                if w.x.0[0] & mask != 0
                    || orbit
                        .as_ref()
                        .is_some_and(|orbit| orbit.canonical_position(&r, w).0 != w)
                {
                    return Err("CUDA emitted invalid distinguished point; stopping".into());
                }
                let w = orbit
                    .as_ref()
                    .map_or(w, |orbit| orbit.normalize(&r, w, phase));
                if let Some(&old) = points.get(&(w.x, w.y)) {
                    if let Some(secret) = r.recover(target, w, old) {
                        scalar = Some(secret);
                        break;
                    }
                } else {
                    if let Some(old) = orbit
                        .is_none()
                        .then(|| points.get(&(w.x, r.negative_y(w.y))).copied())
                        .flatten()
                    {
                        if let Some(secret) = r.recover_opposite(target, w, old) {
                            scalar = Some(secret);
                            break;
                        }
                    } else if points.len() < o.max_points {
                        points.insert((w.x, w.y), w);
                    }
                }
            }
        }
        if scalar.is_some() {
            reason = "solved";
            break;
        }
        // Keep launches short for Windows display-driver watchdogs. The first
        // launch is one batch step; adaptation never exceeds 32 steps.
        if launched.elapsed() < Duration::from_millis(40) {
            iterations = (iterations * 2).min(iteration_cap);
        } else if launched.elapsed() > Duration::from_millis(100) {
            iterations = (iterations / 2).max(1);
        }
        if age > 32 * (1u64 << o.dp_bits) {
            reseeds += 1;
            age = 0;
            states = d.initial_states(
                &r,
                target,
                nonce.wrapping_add(reseeds),
                o.gpu_threads,
                &params,
            )?;
            if let Some(orbit) = &orbit {
                d.canonicalize_initial(&mut states, &mut phases, &params, o.gpu_threads, orbit)?;
            }
        }
        if reported.elapsed() >= Duration::from_secs(10) {
            eprintln!(
                "[cuda] {:.1}s | {:.2} M ops/s | {} DPs",
                start.elapsed().as_secs_f64(),
                (ops - previous_ops) as f64 / search_start.elapsed().as_secs_f64() / 1e6,
                points.len()
            );
            reported = Instant::now();
        }
        if checkpointed.elapsed() >= Duration::from_secs(300) && checkpoint_writer.is_none() {
            if let Some(p) = o.checkpoint {
                checkpoint_writer = Some(start_checkpoint(p, header(&points, ops)));
            }
            checkpointed = Instant::now();
        }
    }
    let search_ms = search_start.elapsed().as_millis() as u64;
    if points.len() >= o.max_points && scalar.is_none() {
        reason = "distinguished-point storage cap";
    }
    if let Some(writer) = checkpoint_writer {
        if let Err(error) = finish_checkpoint(writer) {
            if scalar.is_some() {
                eprintln!("CUDA checkpoint failed; preserving recovered scalar for the verified proof: {error}");
            } else {
                // The synchronous save below rewrites the full snapshot.
                eprintln!(
                    "CUDA background checkpoint failed; writing the final checkpoint: {error}"
                );
            }
        }
    }
    if scalar.is_none() {
        if let Some(path) = o.checkpoint {
            save(path, header(&points, ops))?;
        }
    }
    Ok(Stats {
        scalar,
        ops,
        dps: points.len(),
        compute_ms: previous_ms + start.elapsed().as_millis() as u64,
        setup_ms,
        search_ms,
        search_ops: ops - previous_ops,
        reason,
    })
}

#[cfg(test)]
mod tests;
