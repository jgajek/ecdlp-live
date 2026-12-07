use super::*;
use certificate::Algorithm;
use std::{hint::black_box, time::Instant};
#[derive(clap::Args)]
pub(crate) struct Args {
    #[arg(long,default_value_t=128,value_parser=clap::value_parser!(u32).range(1..=10000))]
    iterations: u32,
    #[arg(long,default_value_t=6,value_parser=clap::value_parser!(u32).range(2..=32))]
    repeats: u32,
}
pub(crate) fn benchmark(args: Args) -> Result<()> {
    let total = Instant::now();
    let start = Instant::now();
    let t = Tate::new()?;
    let setup = start.elapsed();
    let start = Instant::now();
    let g = t.group.generator();
    let points: Vec<_> = [1u32, 17, 123456789]
        .iter()
        .map(|k| t.group.scale(&g, &(*k).into()))
        .collect();
    let input_derivation = start.elapsed();
    let start = Instant::now();
    let algorithms = [Algorithm::Tate, Algorithm::Ate];
    let mut expected = Vec::new();
    for algorithm in algorithms {
        expected.push(
            points
                .iter()
                .map(|p| {
                    algorithm
                        .apply(&t, p)?
                        .ok_or_else(|| "identity benchmark image".into())
                })
                .collect::<Result<Vec<_>>>()?,
        );
    }
    let exponent = &t.n - &t.field.p + 1u32;
    for (tate, ate) in expected[0].iter().zip(&expected[1]) {
        if t.field.pow(*ate, &exponent) != *tate {
            return Err("MNT4 benchmark normalization cross-check failed".into());
        }
    }
    let preflight = start.elapsed();
    let mut samples = Vec::new();
    for repeat in 0..args.repeats {
        for index in if repeat % 2 == 0 { [0, 1] } else { [1, 0] } {
            let start = Instant::now();
            for i in 0..args.iterations {
                let point = i as usize % points.len();
                let result = algorithms[index].apply(black_box(&t), black_box(&points[point]))?;
                if black_box(result) != Some(expected[index][point]) {
                    return Err("MNT4 timed pairing failed its known answer".into());
                }
            }
            samples.push(serde_json::json!({"repeat":repeat,"pairing":algorithms[index],"iterations":args.iterations,
                "elapsed_ns":start.elapsed().as_nanos() as u64}));
        }
    }
    println!(
        "{}",
        serde_json::json!({"schema":"ecdlp-participant/mnt4-benchmark/v1","curve":"mnt4-126","setup_ns":setup.as_nanos() as u64,"samples":samples,
        "input_derivation_ns":input_derivation.as_nanos() as u64,"preflight_ns":preflight.as_nanos() as u64,
        "total_ns":total.elapsed().as_nanos() as u64,"proof_generation_or_replay_included":false,"cli_startup_included":false,
        "target_scalars":["1","11","75bcd15"],"target_membership_and_image_order_checks_included":true,
        "normalizations_cross_checked":true,"verified":true,"complete_nfs":false,
        "arch":std::env::consts::ARCH,"os":std::env::consts::OS})
    );
    Ok(())
}
