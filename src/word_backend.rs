// Shared specialized Crandall kernel. The 80-bit instance preserves its v2
// checkpoint format and transition function; the 96-bit instance uses a distinct magic.
macro_rules! word_backend {
    ($bits:expr, $offset:expr, $curve_b:expr, $order:expr, $gx:expr, $gy:expr, $magic:expr, $curve_id:path) => {
        use ecdlp_core::rho::SplitMix64;
        use std::{
            collections::HashMap,
            fs::{self, File},
            io::Write,
            path::Path,
            sync::{
                atomic::{AtomicBool, AtomicU64, Ordering},
                Mutex,
            },
            time::{Duration, Instant},
        };

        const MASK: u128 = (1u128 << $bits) - 1;
        pub const P: u128 = (1u128 << $bits) - $offset;
        pub const N: u128 = $order;
        const BATCH: usize = 128;
        const BRANCHES: usize = 64;
        const SHARDS: usize = 64;
        type Shard = Mutex<HashMap<u128, (u128, u128, u128)>>;

        #[inline(always)]
        pub fn mul(a: u128, b: u128) -> u128 {
            // Exact double-width product in half-width limbs; 2^bits = offset mod p.
            const M: u128 = (1u128 << ($bits / 2)) - 1;
            // Reduced inputs fit two half-width limbs. Mask the high halves
            // explicitly so LLVM can use widening u64 products for both.
            let (a0, a1, b0, b1) = (a & M, (a >> ($bits / 2)) & M, b & M, (b >> ($bits / 2)) & M);
            let lo = a0 * b0;
            let hi = a1 * b1;
            let cross = (a0 + a1) * (b0 + b1) - lo - hi;
            let low = lo + ((cross & M) << ($bits / 2));
            let high = hi + (cross >> ($bits / 2)) + (low >> $bits);
            let t = (low & MASK) + $offset * high;
            let t = (t & MASK) + $offset * (t >> $bits);
            let t = (t & MASK) + $offset * (t >> $bits);
            if t >= P {
                t - P
            } else {
                t
            }
        }
        #[inline(always)]
        fn add(a: u128, b: u128, m: u128) -> u128 {
            let t = a + b;
            if t >= m {
                t - m
            } else {
                t
            }
        }
        #[inline(always)]
        fn sub(a: u128, b: u128, m: u128) -> u128 {
            if a >= b {
                a - b
            } else {
                m - (b - a)
            }
        }
        fn inverse(mut a: u128, m: u128) -> Option<u128> {
            if a == 0 {
                return None;
            }
            let (mut b, mut x, mut y) = (m, 1u128, 0u128);
            while a != 1 && b != 1 {
                if a == 0 || b == 0 {
                    return None;
                }
                while a & 1 == 0 {
                    a >>= 1;
                    x = if x & 1 == 0 { x >> 1 } else { (x + m) >> 1 };
                }
                while b & 1 == 0 {
                    b >>= 1;
                    y = if y & 1 == 0 { y >> 1 } else { (y + m) >> 1 };
                }
                if a >= b {
                    a -= b;
                    x = sub(x, y, m);
                } else {
                    b -= a;
                    y = sub(y, x, m);
                }
            }
            Some(if a == 1 { x } else { y })
        }
        fn scalar_mul_mod(mut a: u128, mut b: u128) -> u128 {
            let mut out = 0;
            while b > 0 {
                if b & 1 != 0 {
                    out = add(out, a, N);
                }
                a = add(a, a, N);
                b >>= 1;
            }
            out
        }

        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Point {
            Infinity,
            Affine(u128, u128),
        }
        pub const G: Point = Point::Affine($gx, $gy);
        pub fn point_add(a: Point, b: Point) -> Point {
            let (Point::Affine(x, y), Point::Affine(u, v)) = (a, b) else {
                return if a == Point::Infinity { b } else { a };
            };
            let (num, den) = if x == u {
                if add(y, v, P) == 0 {
                    return Point::Infinity;
                }
                (sub(mul(3, mul(x, x)), 3, P), add(y, y, P))
            } else {
                (sub(v, y, P), sub(u, x, P))
            };
            let slope = mul(num, inverse(den, P).expect("nonzero field denominator"));
            let xx = sub(sub(mul(slope, slope), x, P), u, P);
            Point::Affine(xx, sub(mul(slope, sub(x, xx, P)), y, P))
        }
        pub fn point_mul(mut a: Point, mut k: u128) -> Point {
            let mut out = Point::Infinity;
            while k > 0 {
                if k & 1 != 0 {
                    out = point_add(out, a);
                }
                a = point_add(a, a);
                k >>= 1;
            }
            out
        }
        pub fn on_curve(q: Point) -> bool {
            match q {
                Point::Infinity => false,
                Point::Affine(x, y) => {
                    x < P
                        && y < P
                        && mul(y, y) == add(sub(mul(mul(x, x), x), mul(3, x), P), $curve_b, P)
                }
            }
        }
        fn random(rng: &mut SplitMix64) -> u128 {
            ((rng.next_u64() as u128) << 64) | rng.next_u64() as u128
        }
        #[derive(Clone, Copy)]
        struct Walk {
            x: u128,
            y: u128,
            a: u128,
            b: u128,
            steps: u64,
        }
        fn seed(q: Point, rng: &mut SplitMix64) -> Walk {
            loop {
                let (a, b) = (random(rng) % N, random(rng) % N);
                if let Point::Affine(x, y) = point_add(point_mul(G, a), point_mul(q, b)) {
                    return Walk {
                        x,
                        y,
                        a,
                        b,
                        steps: 0,
                    };
                }
            }
        }
        fn table(q: Point, seed: u64) -> [Walk; BRANCHES] {
            let mut rng = SplitMix64::new(seed);
            std::array::from_fn(|_| self::seed(q, &mut rng))
        }
        #[inline(always)]
        fn branch(x: u128, y: u128) -> usize {
            // A deterministic hash independent of the distinguished-point low-bit mask.
            (((x as u64) ^ ((x >> 64) as u64).rotate_left(17) ^ (y as u64).rotate_left(31))
                .wrapping_mul(0x9e3779b97f4a7c15)
                >> 58) as usize
        }
        fn batch(
            walks: &mut [Walk; BATCH],
            table: &[Walk; BRANCHES],
            q: Point,
            rng: &mut SplitMix64,
        ) {
            let mut prefix = [0u128; BATCH];
            let mut diffs = [0u128; BATCH];
            let mut indices = [0usize; BATCH];
            let mut product = 1;
            for i in 0..BATCH {
                let w = walks[i];
                let j = branch(w.x, w.y);
                indices[i] = j;
                let d = sub(table[j].x, w.x, P);
                diffs[i] = d;
                if d != 0 {
                    product = mul(product, d);
                }
                prefix[i] = product;
            }
            let mut inv = inverse(product, P).expect("nonzero batch product");
            for i in (0..BATCH).rev() {
                let w = &mut walks[i];
                let t = table[indices[i]];
                let next = if diffs[i] == 0 {
                    point_add(Point::Affine(w.x, w.y), Point::Affine(t.x, t.y))
                } else {
                    let d = mul(inv, if i == 0 { 1 } else { prefix[i - 1] });
                    inv = mul(inv, diffs[i]);
                    let slope = mul(sub(t.y, w.y, P), d);
                    let xx = sub(sub(mul(slope, slope), w.x, P), t.x, P);
                    Point::Affine(xx, sub(mul(slope, sub(w.x, xx, P)), w.y, P))
                };
                match next {
                    Point::Infinity => *w = seed(q, rng),
                    Point::Affine(x, y) => {
                        w.x = x;
                        w.y = y;
                        w.a = add(w.a, t.a, N);
                        w.b = add(w.b, t.b, N);
                        w.steps += 1;
                    }
                }
            }
        }
        fn collision(q: Point, left: Walk, right: Walk) -> Option<u128> {
            let (num, den) = if left.y == right.y {
                (sub(right.a, left.a, N), sub(left.b, right.b, N))
            } else {
                (sub(0, add(left.a, right.a, N), N), add(left.b, right.b, N))
            };
            let d = scalar_mul_mod(num, inverse(den, N)?);
            (d != 0 && point_mul(G, d) == q).then_some(d)
        }

        pub struct Stats {
            pub scalar: Option<u128>,
            pub ops: u64,
            pub dps: u64,
            pub compute_ms: u64,
        }
        pub struct Options<'a> {
            pub threads: usize,
            pub dp_bits: u32,
            pub seed: u64,
            pub seconds: u64,
            pub checkpoint: Option<&'a Path>,
        }

        fn write_checkpoint(
            path: &Path,
            q: Point,
            options: &Options<'_>,
            shards: &[Shard],
            ops: u64,
            compute_ms: u64,
        ) -> crate::Result<()> {
            let Point::Affine(x, y) = q else {
                return Err("identity target".into());
            };
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                fs::create_dir_all(parent)?;
            }
            let tmp = crate::runtime::sidecar(path, ".checkpoint.tmp");
            let mut file = std::io::BufWriter::new(File::create(&tmp)?);
            file.write_all($magic)?;
            for value in [
                x,
                y,
                options.seed as u128,
                options.dp_bits as u128,
                ops as u128,
                compute_ms as u128,
            ] {
                file.write_all(&value.to_le_bytes())?;
            }
            for shard in shards {
                // Lock one shard at a time; other workers continue to make progress.
                let entries: Vec<_> = shard
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|(&x, &(y, a, b))| (x, y, a, b))
                    .collect();
                for (x, y, a, b) in entries {
                    for value in [x, y, a, b] {
                        file.write_all(&value.to_le_bytes())?;
                    }
                }
            }
            file.flush()?;
            file.get_ref().sync_all()?;
            drop(file);
            fs::rename(tmp, path)?;
            Ok(())
        }
        fn load_checkpoint(
            path: &Path,
            q: Point,
            options: &Options<'_>,
            shards: &[Shard],
        ) -> crate::Result<(u64, u64)> {
            let bytes = fs::read(path)?;
            if bytes.len() < 104 || &bytes[..8] != $magic || (bytes.len() - 104) % 64 != 0 {
                return Err("invalid checkpoint format".into());
            }
            let value =
                |offset: usize| u128::from_le_bytes(bytes[offset..offset + 16].try_into().unwrap());
            if q != Point::Affine(value(8), value(24))
                || value(40) != options.seed as u128
                || value(56) != options.dp_bits as u128
            {
                return Err("checkpoint target, seed or dp-bits mismatch".into());
            }
            let mask = (1u128 << options.dp_bits) - 1;
            for offset in (104..bytes.len()).step_by(64) {
                let (x, y, a, b) = (
                    value(offset),
                    value(offset + 16),
                    value(offset + 32),
                    value(offset + 48),
                );
                if !on_curve(Point::Affine(x, y)) || a >= N || b >= N || x & mask != 0 {
                    return Err("invalid checkpoint record".into());
                }
                let shard = ((x >> options.dp_bits) as usize) & (SHARDS - 1);
                shards[shard].lock().unwrap().insert(x, (y, a, b));
            }
            Ok((u64::try_from(value(72))?, u64::try_from(value(88))?))
        }

        pub fn solve(q: Point, options: Options<'_>) -> crate::Result<Stats> {
            let _checkpoint_lock = crate::runtime::lock_checkpoint(options.checkpoint)?;
            if !on_curve(q) || point_mul(q, N) != Point::Infinity {
                return Err("invalid Crandall subgroup target".into());
            }
            if !(1..=30).contains(&options.dp_bits) || options.threads == 0 {
                return Err("invalid wide solver options".into());
            }
            let steps = table(q, options.seed);
            let shards: Vec<Shard> = (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect();
            let (previous_ops, previous_ms) =
                if let Some(path) = options.checkpoint.filter(|p| p.exists()) {
                    load_checkpoint(path, q, &options, &shards)?
                } else {
                    (0, 0)
                };
            let ops = AtomicU64::new(previous_ops);
            let dps = AtomicU64::new(shards.iter().map(|s| s.lock().unwrap().len() as u64).sum());
            let done = AtomicBool::new(false);
            let result = Mutex::new(None);
            let start = Instant::now();
            let mask = (1u128 << options.dp_bits) - 1;
            let fresh_seed = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(1) as u64;
            std::thread::scope(|scope| {
                for tid in 0..options.threads {
                    let (steps, shards, ops, dps, done, result, options) =
                        (&steps, &shards, &ops, &dps, &done, &result, &options);
                    scope.spawn(move || {
                        let mut rng = SplitMix64::new(
                            fresh_seed ^ (tid as u64).wrapping_mul(0x9e3779b97f4a7c15),
                        );
                        let mut walks = std::array::from_fn(|_| seed(q, &mut rng));
                        while !done.load(Ordering::Relaxed) {
                            let mut points = Vec::new();
                            for _ in 0..64 {
                                batch(&mut walks, steps, q, &mut rng);
                                for (i, w) in walks.iter_mut().enumerate() {
                                    if w.x & mask == 0 {
                                        points.push((i, *w));
                                        w.steps = 0;
                                    } else if w.steps > 32 * (1u64 << options.dp_bits) {
                                        *w = seed(q, &mut rng);
                                    }
                                }
                            }
                            ops.fetch_add((64 * BATCH) as u64, Ordering::Relaxed);
                            for (i, w) in points {
                                let shard = ((w.x >> options.dp_bits) as usize) & (SHARDS - 1);
                                let mut map = shards[shard].lock().unwrap();
                                if let Some(&(y, a, b)) = map.get(&w.x) {
                                    drop(map);
                                    if let Some(d) = collision(
                                        q,
                                        w,
                                        Walk {
                                            x: w.x,
                                            y,
                                            a,
                                            b,
                                            steps: 0,
                                        },
                                    ) {
                                        *result.lock().unwrap() = Some(d);
                                        done.store(true, Ordering::Release);
                                        break;
                                    }
                                    walks[i] = seed(q, &mut rng);
                                } else {
                                    map.insert(w.x, (w.y, w.a, w.b));
                                    dps.fetch_add(1, Ordering::Relaxed);
                                }
                            }
                            if start.elapsed() >= Duration::from_secs(options.seconds) {
                                done.store(true, Ordering::Release);
                            }
                        }
                    });
                }
                let mut last_report = Instant::now();
                let mut last_checkpoint = Instant::now();
                while !done.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(250));
                    if last_report.elapsed() >= Duration::from_secs(10) {
                        let work = ops.load(Ordering::Relaxed) - previous_ops;
                        eprintln!(
                            "[wide] {:.1}s | {:.2} M ops/s | {} total ops | {} DPs",
                            start.elapsed().as_secs_f64(),
                            work as f64 / start.elapsed().as_secs_f64() / 1e6,
                            ops.load(Ordering::Relaxed),
                            dps.load(Ordering::Relaxed)
                        );
                        last_report = Instant::now();
                    }
                    if last_checkpoint.elapsed() >= Duration::from_secs(300) {
                        if let Some(path) = options.checkpoint {
                            if let Err(e) = write_checkpoint(
                                path,
                                q,
                                &options,
                                &shards,
                                ops.load(Ordering::Relaxed),
                                previous_ms + start.elapsed().as_millis() as u64,
                            ) {
                                eprintln!("Checkpoint failed: {e}");
                            }
                        }
                        last_checkpoint = Instant::now();
                    }
                }
            });
            if let Some(path) = options.checkpoint {
                if let Err(e) = write_checkpoint(
                    path,
                    q,
                    &options,
                    &shards,
                    ops.load(Ordering::Relaxed),
                    previous_ms + start.elapsed().as_millis() as u64,
                ) {
                    if result.lock().unwrap().is_none() {
                        return Err(e);
                    }
                    eprintln!("Final checkpoint failed; preserving solved proof instead: {e}");
                }
            }
            let scalar = *result.lock().unwrap();
            Ok(Stats {
                scalar,
                ops: ops.load(Ordering::Relaxed),
                dps: dps.load(Ordering::Relaxed),
                compute_ms: previous_ms + start.elapsed().as_millis() as u64,
            })
        }

        #[cfg(test)]
        mod tests {
            use super::*;
            use num_bigint::BigUint;
            #[test]
            fn multiplication_and_inversion_match_big_integers() {
                let mut rng = SplitMix64::new(42);
                let mut values = vec![0, 1, 2, 64, 65, P / 2, P - 65, P - 2, P - 1];
                for _ in 0..1000 {
                    values.push(random(&mut rng) % P);
                }
                for &a in &values {
                    for &b in &values[..20] {
                        assert_eq!(
                            BigUint::from(mul(a, b)),
                            BigUint::from(a) * BigUint::from(b) % BigUint::from(P)
                        );
                    }
                    if a != 0 {
                        assert_eq!(mul(a, inverse(a, P).unwrap()), 1);
                    }
                    let scalar = a % N;
                    let other = random(&mut rng) % N;
                    assert_eq!(
                        BigUint::from(scalar_mul_mod(scalar, other)),
                        BigUint::from(scalar) * BigUint::from(other) % BigUint::from(N)
                    );
                    if scalar != 0 {
                        assert_eq!(scalar_mul_mod(scalar, inverse(scalar, N).unwrap()), 1);
                    }
                }
                assert_eq!(inverse(0, P), None);
            }
            #[test]
            fn point_arithmetic_matches_reference_and_batch_preserves_invariants() {
                use ecdlp_core::big_weierstrass::{BigPoint, BigWeierstrassCurve};
                let reference = BigWeierstrassCurve::for_curve($curve_id).unwrap();
                assert!(on_curve(G));
                assert_eq!(point_mul(G, N), Point::Infinity);
                let mut rng = SplitMix64::new(123);
                for k in [1, 2, 3, 0x123456789abcdef01234, N - 1] {
                    let Point::Affine(x, y) = point_mul(G, k) else {
                        panic!("identity");
                    };
                    assert_eq!(
                        reference.scalar_mul(&reference.generator(), &BigUint::from(k)),
                        BigPoint::Affine(BigUint::from(x), BigUint::from(y))
                    );
                }
                let q = point_mul(G, 987654321);
                let table = table(q, 42);
                let mut walks = std::array::from_fn(|_| seed(q, &mut rng));
                // A constant table forces the zero-denominator doubling and infinity paths.
                let constant = [table[0]; BRANCHES];
                walks[0] = table[0];
                walks[1] = Walk {
                    x: table[0].x,
                    y: P - table[0].y,
                    a: sub(0, table[0].a, N),
                    b: sub(0, table[0].b, N),
                    steps: 0,
                };
                batch(&mut walks, &constant, q, &mut rng);
                for _ in 0..10 {
                    batch(&mut walks, &table, q, &mut rng);
                }
                for w in walks {
                    assert!(on_curve(Point::Affine(w.x, w.y)));
                    assert_eq!(
                        Point::Affine(w.x, w.y),
                        point_add(point_mul(G, w.a), point_mul(q, w.b))
                    );
                }
            }
            #[test]
            fn collision_recovers_known_answer_with_both_point_signs() {
                let d = 0x123456789abcdef01234;
                let q = point_mul(G, d);
                let a = 13;
                let b = 17;
                let Point::Affine(x, y) = point_add(point_mul(G, a), point_mul(q, b)) else {
                    panic!()
                };
                let left = Walk {
                    x,
                    y,
                    a,
                    b,
                    steps: 0,
                };
                let other_b = 29;
                let other_a = sub(
                    add(a, scalar_mul_mod(b, d), N),
                    scalar_mul_mod(other_b, d),
                    N,
                );
                let right = Walk {
                    x,
                    y,
                    a: other_a,
                    b: other_b,
                    steps: 0,
                };
                assert_eq!(collision(q, left, right), Some(d));
                assert_eq!(
                    collision(
                        q,
                        left,
                        Walk {
                            x,
                            y: P - y,
                            a: sub(0, right.a, N),
                            b: sub(0, right.b, N),
                            steps: 0
                        }
                    ),
                    Some(d)
                );
                assert_eq!(collision(q, left, left), None);
            }

            #[test]
            fn checkpoint_roundtrip_rejects_wrong_target_and_truncation() {
                let path = std::env::temp_dir().join(format!(
                    "{}-checkpoint-{}.bin",
                    $curve_id.as_str(),
                    std::process::id()
                ));
                let q = point_mul(G, 12345);
                let options = Options {
                    threads: 1,
                    dp_bits: 1,
                    seed: 42,
                    seconds: 1,
                    checkpoint: None,
                };
                let shards: Vec<Shard> = (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect();
                let mut rng = SplitMix64::new(7);
                let w = loop {
                    let w = seed(q, &mut rng);
                    if w.x & 1 == 0 {
                        break w;
                    }
                };
                let index = ((w.x >> 1) as usize) & (SHARDS - 1);
                shards[index].lock().unwrap().insert(w.x, (w.y, w.a, w.b));
                write_checkpoint(&path, q, &options, &shards, 123456, 789).unwrap();
                let restored: Vec<Shard> =
                    (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect();
                assert_eq!(
                    load_checkpoint(&path, q, &options, &restored).unwrap(),
                    (123456, 789)
                );
                assert_eq!(
                    restored[index].lock().unwrap().get(&w.x),
                    Some(&(w.y, w.a, w.b))
                );
                assert!(load_checkpoint(&path, G, &options, &restored).is_err());
                let mut bytes = fs::read(&path).unwrap();
                bytes.pop();
                fs::write(&path, bytes).unwrap();
                assert!(load_checkpoint(&path, q, &options, &restored).is_err());
                fs::remove_file(path).unwrap();
            }
        }
    };
}
