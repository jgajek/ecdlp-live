// Shared specialized Crandall kernel. The 80-bit instance preserves its v2
// checkpoint format and transition function; the 96-bit instance uses a distinct magic.
macro_rules! word_backend {
    ($bits:expr, $offset:expr, $curve_b:expr, $order:expr, $gx:expr, $gy:expr, $magic:expr, $neg_magic:expr, $curve_id:path) => {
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
        // Two folds need only one final subtraction when offset^2 + 2*offset < 2^bits.
        const _: () = assert!(($offset as u128) * (($offset as u128) + 2) < (1u128 << $bits));
        pub const N: u128 = $order;
        const BATCH: usize = 1024;
        fn boxed_batch<T>(items: Vec<T>) -> Box<[T; BATCH]> {
            items
                .into_boxed_slice()
                .try_into()
                .ok()
                .expect("exact batch length")
        }
        const BRANCHES: usize = 64;
        const SHARDS: usize = 64;
        const CYCLE_WINDOW: usize = 12;
        // Bernstein/Lange/Schwabe, PKC 2011, section 3: longer fruitless
        // cycles occur much less often than two-cycles. Our scalar check
        // costs only a coordinate comparison unless an escape is needed, so
        // keep the existing short-cycle cadence and scan longer cycles less.
        const CYCLE_CHECK_INTERVAL: u64 = 8;
        const LONG_CYCLE_CHECK_INTERVAL: u64 = 128;
        type Shard = Mutex<HashMap<u128, (u128, u128, u128)>>;
        // The seeded walk stores only its starting coefficients and length at a
        // distinguished point. Coefficients are reconstructed after a collision.
        type SeededShard = Mutex<HashMap<u128, (u128, u128, u128, u64)>>;

        #[inline(always)]
        pub fn mul(a: u128, b: u128) -> u128 {
            // Exact double-width product in half-width limbs; 2^bits = offset mod p.
            const M: u128 = (1u128 << ($bits / 2)) - 1;
            // Reduced inputs fit two half-width limbs. Mask the high halves
            // explicitly so LLVM can use widening u64 products for both.
            let (a0, a1, b0, b1) = (a & M, (a >> ($bits / 2)) & M, b & M, (b >> ($bits / 2)) & M);
            // Independent half-width products shorten the dependency chain on
            // CPUs where an extra multiply is cheaper than Karatsuba's two
            // additions and dependent subtractions. The complete signed
            // ECDLP-80 comparison is archived with the workstation benchmarks.
            let lo = a0 * b0;
            let hi = a1 * b1;
            let cross = a0 * b1 + a1 * b0;
            let low = lo + ((cross & M) << ($bits / 2));
            let high = hi + (cross >> ($bits / 2)) + (low >> $bits);
            let t = (low & MASK) + $offset * high;
            let t = (t & MASK) + $offset * (t >> $bits);
            // After the first fold, t < (offset + 1) * 2^bits, so the
            // second fold is below 2^bits + offset^2. For offsets 65 and 17,
            // this is below 2P and one subtraction finishes the reduction.
            debug_assert!(t < 2 * P);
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
        #[inline(always)]
        fn canonicalize<const NEG: bool>(w: &mut Walk) {
            if NEG && w.y & 1 != 0 {
                w.y = P - w.y;
                w.a = sub(0, w.a, N);
                w.b = sub(0, w.b, N);
            }
        }
        fn seed<const NEG: bool>(q: Point, rng: &mut SplitMix64) -> Walk {
            loop {
                let (a, b) = (random(rng) % N, random(rng) % N);
                if let Point::Affine(x, y) = point_add(point_mul(G, a), point_mul(q, b)) {
                    let mut walk = Walk {
                        x,
                        y,
                        a,
                        b,
                        steps: 0,
                    };
                    canonicalize::<NEG>(&mut walk);
                    return walk;
                }
            }
        }
        fn table<const NEG: bool>(q: Point, seed: u64) -> [Walk; BRANCHES] {
            let mut rng = SplitMix64::new(seed);
            std::array::from_fn(|_| self::seed::<NEG>(q, &mut rng))
        }
        #[derive(Clone, Copy)]
        struct History {
            recent: [Walk; CYCLE_WINDOW],
            len: usize,
            next: usize,
        }
        impl History {
            fn new() -> Self {
                Self {
                    recent: [Walk {
                        x: 0,
                        y: 0,
                        a: 0,
                        b: 0,
                        steps: 0,
                    }; CYCLE_WINDOW],
                    len: 0,
                    next: 0,
                }
            }
            fn push(&mut self, walk: Walk) {
                self.recent[self.next] = walk;
                self.next = (self.next + 1) % CYCLE_WINDOW;
                self.len = (self.len + 1).min(CYCLE_WINDOW);
            }
            fn ago(&self, steps: usize) -> Walk {
                self.recent[(self.next + CYCLE_WINDOW - steps) % CYCLE_WINDOW]
            }
            fn clear(&mut self) {
                self.len = 0;
                self.next = 0;
            }
        }
        // The search only needs coordinates to recognize and escape a cycle.
        // Exact coefficients are kept in the full history used by replay.
        #[derive(Clone, Copy)]
        struct CyclePoint {
            x: u128,
            y: u128,
        }
        #[derive(Clone, Copy)]
        struct CompactHistory {
            recent: [CyclePoint; CYCLE_WINDOW],
            len: usize,
            next: usize,
        }
        impl CompactHistory {
            fn new() -> Self {
                Self {
                    recent: [CyclePoint { x: 0, y: 0 }; CYCLE_WINDOW],
                    len: 0,
                    next: 0,
                }
            }
            fn push(&mut self, walk: CyclePoint) {
                self.recent[self.next] = walk;
                self.next = (self.next + 1) % CYCLE_WINDOW;
                self.len = (self.len + 1).min(CYCLE_WINDOW);
            }
            fn ago(&self, steps: usize) -> CyclePoint {
                self.recent[(self.next + CYCLE_WINDOW - steps) % CYCLE_WINDOW]
            }
            fn clear(&mut self) {
                self.len = 0;
                self.next = 0;
            }
        }
        #[inline(always)]
        fn branch(x: u128, y: u128) -> usize {
            // A deterministic hash independent of the distinguished-point low-bit mask.
            (((x as u64) ^ ((x >> 64) as u64).rotate_left(17) ^ (y as u64).rotate_left(31))
                .wrapping_mul(0x9e3779b97f4a7c15)
                >> 58) as usize
        }
        fn escape_cycles(
            walks: &mut [Walk; BATCH],
            histories: &mut [History; BATCH],
            max_length: usize,
            pending: &mut Vec<(usize, Walk)>,
        ) -> u64 {
            pending.clear();
            for (i, w) in walks.iter().enumerate() {
                let history = &histories[i];
                for length in (2..=max_length.min(history.len)).step_by(2) {
                    if w.x != history.ago(length).x {
                        continue;
                    }
                    let mut least = *w;
                    for back in 1..length {
                        let candidate = history.ago(back);
                        if (candidate.x, candidate.y) < (least.x, least.y) {
                            least = candidate;
                        }
                    }
                    pending.push((i, least));
                    break;
                }
            }
            if pending.is_empty() {
                return 0;
            }
            // One Montgomery batch inversion covers all escape doublings.
            let mut prefixes = [0u128; BATCH];
            let mut denominators = [0u128; BATCH];
            let mut product = 1;
            for (j, (_, least)) in pending.iter().enumerate() {
                prefixes[j] = product;
                denominators[j] = add(least.y, least.y, P);
                product = mul(product, denominators[j]);
            }
            let mut inverse_product = inverse(product, P).expect("nonzero cycle doubling product");
            for j in (0..pending.len()).rev() {
                let (i, least) = pending[j];
                let inverse_denominator = mul(inverse_product, prefixes[j]);
                inverse_product = mul(inverse_product, denominators[j]);
                let numerator = sub(mul(3, mul(least.x, least.x)), 3, P);
                let slope = mul(numerator, inverse_denominator);
                let x = sub(mul(slope, slope), add(least.x, least.x, P), P);
                let y = sub(mul(slope, sub(least.x, x, P)), least.y, P);
                let w = &mut walks[i];
                w.x = x;
                w.y = y;
                w.a = add(least.a, least.a, N);
                w.b = add(least.b, least.b, N);
                w.steps += 1;
                canonicalize::<true>(w);
                histories[i].clear();
            }
            pending.len() as u64
        }
        fn batch<const NEG: bool>(
            walks: &mut [Walk; BATCH],
            table: &[Walk; BRANCHES],
            q: Point,
            rng: &mut SplitMix64,
            histories: &mut [History; BATCH],
            cycle_check_length: usize,
            cycle_scratch: &mut Vec<(usize, Walk)>,
        ) -> u64 {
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
                let old = *w;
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
                    Point::Infinity => {
                        *w = seed::<NEG>(q, rng);
                        if NEG {
                            histories[i].clear();
                        }
                    }
                    Point::Affine(x, y) => {
                        w.x = x;
                        w.y = y;
                        w.a = add(w.a, t.a, N);
                        w.b = add(w.b, t.b, N);
                        w.steps += 1;
                        if NEG {
                            canonicalize::<NEG>(w);
                            histories[i].push(old);
                        }
                    }
                }
            }
            if NEG && cycle_check_length != 0 {
                escape_cycles(walks, histories, cycle_check_length, cycle_scratch)
            } else {
                0
            }
        }
        fn batch_seeded<const NEG: bool>(
            walks: &mut [Walk; BATCH],
            table: &[Walk; BRANCHES],
            q: Point,
            rng: &mut SplitMix64,
            mut histories: Option<&mut [CompactHistory; BATCH]>,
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
                let old = CyclePoint { x: w.x, y: w.y };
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
                    Point::Infinity => {
                        *w = seed::<NEG>(q, rng);
                        if NEG {
                            histories.as_deref_mut().expect("negation history")[i].clear();
                        }
                    }
                    Point::Affine(x, y) => {
                        w.x = x;
                        // Seeded walks retain their starting coefficients. A
                        // sign change is reconstructed only on collision.
                        w.y = if NEG && y & 1 != 0 { P - y } else { y };
                        w.steps += 1;
                        if NEG {
                            let history =
                                &mut histories.as_deref_mut().expect("negation history")[i];
                            if w.steps == 0 {
                                history.clear();
                            } else {
                                history.push(old);
                            }
                        }
                    }
                }
            }
        }
        fn seeded_cycle_candidate(w: Walk, history: &History) -> Option<Walk> {
            let max_length = cycle_check_length(w.steps);
            for length in (2..=max_length.min(history.len)).step_by(2) {
                if w.x != history.ago(length).x {
                    continue;
                }
                let mut least = w;
                for back in 1..length {
                    let candidate = history.ago(back);
                    if (candidate.x, candidate.y) < (least.x, least.y) {
                        least = candidate;
                    }
                }
                return Some(least);
            }
            None
        }
        fn seeded_cycle_candidate_compact(w: Walk, history: &CompactHistory) -> Option<CyclePoint> {
            let max_length = cycle_check_length(w.steps);
            for length in (2..=max_length.min(history.len)).step_by(2) {
                if w.x != history.ago(length).x {
                    continue;
                }
                let mut least = CyclePoint { x: w.x, y: w.y };
                for back in 1..length {
                    let candidate = history.ago(back);
                    if (candidate.x, candidate.y) < (least.x, least.y) {
                        least = candidate;
                    }
                }
                return Some(least);
            }
            None
        }
        fn batch_seeded_negating(
            walks: &mut [Walk; BATCH],
            table: &[Walk; BRANCHES],
            q: Point,
            rng: &mut SplitMix64,
            histories: &mut [CompactHistory; BATCH],
            pending: &mut Vec<(usize, CyclePoint)>,
        ) -> u64 {
            batch_seeded::<true>(walks, table, q, rng, Some(histories));
            pending.clear();
            for i in 0..BATCH {
                if walks[i].steps == 0 {
                    continue;
                }
                if let Some(least) = seeded_cycle_candidate_compact(walks[i], &histories[i]) {
                    pending.push((i, least));
                }
            }
            if pending.is_empty() {
                return 0;
            }
            let mut prefixes = [0u128; BATCH];
            let mut denominators = [0u128; BATCH];
            let mut product = 1;
            for (j, (_, least)) in pending.iter().enumerate() {
                prefixes[j] = product;
                denominators[j] = add(least.y, least.y, P);
                product = mul(product, denominators[j]);
            }
            let mut inverse_product = inverse(product, P).expect("nonzero cycle doubling product");
            for j in (0..pending.len()).rev() {
                let (i, least) = pending[j];
                let inverse_denominator = mul(inverse_product, prefixes[j]);
                inverse_product = mul(inverse_product, denominators[j]);
                let numerator = sub(mul(3, mul(least.x, least.x)), 3, P);
                let slope = mul(numerator, inverse_denominator);
                let x = sub(mul(slope, slope), add(least.x, least.x, P), P);
                let y = sub(mul(slope, sub(least.x, x, P)), least.y, P);
                walks[i].x = x;
                walks[i].y = if y & 1 != 0 { P - y } else { y };
                walks[i].steps += 1;
                histories[i].clear();
            }
            pending.len() as u64
        }
        fn retrace_seeded<const NEG: bool>(
            q: Point,
            table: &[Walk; BRANCHES],
            endpoint: Point,
            seed_a: u128,
            seed_b: u128,
            steps: u64,
        ) -> Option<Walk> {
            let mut point = point_add(point_mul(G, seed_a), point_mul(q, seed_b));
            let (mut a, mut b) = (seed_a, seed_b);
            let mut history = History::new();
            let mut progressed = 0u64;
            while progressed < steps {
                let Point::Affine(x, y) = point else {
                    return None;
                };
                let old = Walk {
                    x,
                    y,
                    a,
                    b,
                    steps: progressed,
                };
                let t = table[branch(x, y)];
                point = point_add(point, Point::Affine(t.x, t.y));
                a = add(a, t.a, N);
                b = add(b, t.b, N);
                progressed += 1;
                if NEG {
                    let Point::Affine(nx, ny) = point else {
                        return None;
                    };
                    let mut current = Walk {
                        x: nx,
                        y: ny,
                        a,
                        b,
                        steps: progressed,
                    };
                    canonicalize::<true>(&mut current);
                    history.push(old);
                    if let Some(least) = seeded_cycle_candidate(current, &history) {
                        point = point_add(
                            Point::Affine(least.x, least.y),
                            Point::Affine(least.x, least.y),
                        );
                        a = add(least.a, least.a, N);
                        b = add(least.b, least.b, N);
                        progressed += 1;
                        let Point::Affine(ex, ey) = point else {
                            return None;
                        };
                        current = Walk {
                            x: ex,
                            y: ey,
                            a,
                            b,
                            steps: progressed,
                        };
                        canonicalize::<true>(&mut current);
                        history.clear();
                    }
                    point = Point::Affine(current.x, current.y);
                    a = current.a;
                    b = current.b;
                }
            }
            if progressed != steps {
                return None;
            }
            if point != endpoint {
                return None;
            }
            let Point::Affine(x, y) = point else {
                return None;
            };
            Some(Walk { x, y, a, b, steps })
        }
        fn cycle_check_length(iteration: u64) -> usize {
            if iteration % LONG_CYCLE_CHECK_INTERVAL == 0 {
                CYCLE_WINDOW
            } else if iteration % CYCLE_CHECK_INTERVAL == 0 {
                2
            } else {
                0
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

        fn write_checkpoint<const NEG: bool>(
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
            file.write_all(if NEG { $neg_magic } else { $magic })?;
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
        fn load_checkpoint<const NEG: bool>(
            path: &Path,
            q: Point,
            options: &Options<'_>,
            shards: &[Shard],
        ) -> crate::Result<(u64, u64)> {
            let bytes = fs::read(path)?;
            if bytes.len() < 104
                || &bytes[..8] != if NEG { $neg_magic } else { $magic }
                || (bytes.len() - 104) % 64 != 0
            {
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
                if !on_curve(Point::Affine(x, y))
                    || (NEG && y & 1 != 0)
                    || a >= N
                    || b >= N
                    || x & mask != 0
                {
                    return Err("invalid checkpoint record".into());
                }
                let shard = ((x >> options.dp_bits) as usize) & (SHARDS - 1);
                shards[shard].lock().unwrap().insert(x, (y, a, b));
            }
            Ok((u64::try_from(value(72))?, u64::try_from(value(88))?))
        }

        fn seeded_magic<const NEG: bool>() -> &'static [u8; 8] {
            match ($bits, NEG) {
                (80, false) => b"ECDLS80\x01",
                (80, true) => b"ECDLS80\x02",
                (_, false) => b"ECDLS96\x01",
                (_, true) => b"ECDLS96\x02",
            }
        }
        fn write_seeded_checkpoint<const NEG: bool>(
            path: &Path,
            q: Point,
            options: &Options<'_>,
            shards: &[SeededShard],
            ops: u64,
            compute_ms: u64,
        ) -> crate::Result<()> {
            use sha2::Digest;
            let Point::Affine(x, y) = q else {
                return Err("identity target".into());
            };
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                fs::create_dir_all(parent)?;
            }
            let tmp = crate::runtime::sidecar(path, ".checkpoint.tmp");
            let mut file = std::io::BufWriter::new(File::create(&tmp)?);
            let mut digest = sha2::Sha256::new();
            file.write_all(seeded_magic::<NEG>())?;
            digest.update(seeded_magic::<NEG>());
            for value in [
                x,
                y,
                options.seed as u128,
                options.dp_bits as u128,
                ops as u128,
                compute_ms as u128,
            ] {
                let bytes = value.to_le_bytes();
                file.write_all(&bytes)?;
                digest.update(bytes);
            }
            for shard in shards {
                let entries: Vec<_> = shard
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|(&x, &(y, a, b, steps))| (x, y, a, b, steps))
                    .collect();
                for (x, y, a, b, steps) in entries {
                    for value in [x, y, a, b, steps as u128] {
                        let bytes = value.to_le_bytes();
                        file.write_all(&bytes)?;
                        digest.update(bytes);
                    }
                }
            }
            file.write_all(&digest.finalize())?;
            file.flush()?;
            file.get_ref().sync_all()?;
            drop(file);
            fs::rename(tmp, path)?;
            Ok(())
        }
        fn load_seeded_checkpoint<const NEG: bool>(
            path: &Path,
            q: Point,
            options: &Options<'_>,
            shards: &[SeededShard],
        ) -> crate::Result<(u64, u64)> {
            use sha2::Digest;
            let bytes = fs::read(path)?;
            if bytes.len() < 136
                || &bytes[..8] != seeded_magic::<NEG>()
                || (bytes.len() - 136) % 80 != 0
            {
                return Err("invalid seeded checkpoint format".into());
            }
            let records_end = bytes.len() - 32;
            let actual: [u8; 32] = sha2::Sha256::digest(&bytes[..records_end]).into();
            if actual[..] != bytes[records_end..] {
                return Err("seeded checkpoint checksum mismatch".into());
            }
            let value =
                |offset: usize| u128::from_le_bytes(bytes[offset..offset + 16].try_into().unwrap());
            if q != Point::Affine(value(8), value(24))
                || value(40) != options.seed as u128
                || value(56) != options.dp_bits as u128
            {
                return Err("seeded checkpoint target, seed or dp-bits mismatch".into());
            }
            let mask = (1u128 << options.dp_bits) - 1;
            let max_steps = 32 * (1u64 << options.dp_bits);
            for offset in (104..records_end).step_by(80) {
                let (x, y, a, b, raw_steps) = (
                    value(offset),
                    value(offset + 16),
                    value(offset + 32),
                    value(offset + 48),
                    value(offset + 64),
                );
                if !on_curve(Point::Affine(x, y))
                    || (NEG && y & 1 != 0)
                    || a >= N
                    || b >= N
                    || x & mask != 0
                    || raw_steps > max_steps as u128
                {
                    return Err("invalid seeded checkpoint record".into());
                }
                let shard = ((x >> options.dp_bits) as usize) & (SHARDS - 1);
                let mut map = shards[shard].lock().unwrap();
                if map.insert(x, (y, a, b, raw_steps as u64)).is_some() {
                    return Err("duplicate seeded checkpoint record".into());
                }
            }
            Ok((u64::try_from(value(72))?, u64::try_from(value(88))?))
        }

        pub fn solve(q: Point, options: Options<'_>) -> crate::Result<Stats> {
            solve_inner::<false>(q, options)
        }
        pub fn solve_negating(q: Point, options: Options<'_>) -> crate::Result<Stats> {
            solve_inner::<true>(q, options)
        }
        pub fn solve_seeded(q: Point, options: Options<'_>) -> crate::Result<Stats> {
            solve_seeded_inner::<false>(q, options)
        }
        pub fn solve_seeded_negating(q: Point, options: Options<'_>) -> crate::Result<Stats> {
            solve_seeded_inner::<true>(q, options)
        }
        fn solve_seeded_inner<const NEG: bool>(
            q: Point,
            options: Options<'_>,
        ) -> crate::Result<Stats> {
            let _checkpoint_lock = crate::runtime::lock_checkpoint(options.checkpoint)?;
            if !on_curve(q) || point_mul(q, N) != Point::Infinity {
                return Err("invalid seeded Crandall subgroup target".into());
            }
            if !(1..=30).contains(&options.dp_bits) || options.threads == 0 {
                return Err("invalid seeded wide solver options".into());
            }
            let table = table::<NEG>(q, options.seed);
            let shards: Vec<SeededShard> =
                (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect();
            let (previous_ops, previous_ms) =
                if let Some(path) = options.checkpoint.filter(|p| p.exists()) {
                    load_seeded_checkpoint::<NEG>(path, q, &options, &shards)?
                } else {
                    (0, 0)
                };
            let ops = AtomicU64::new(previous_ops);
            let dps = AtomicU64::new(shards.iter().map(|s| s.lock().unwrap().len() as u64).sum());
            let done = AtomicBool::new(false);
            let result = Mutex::new(None);
            let failure = Mutex::new(None::<String>);
            let start = Instant::now();
            let mask = (1u128 << options.dp_bits) - 1;
            let max_steps = 32 * (1u64 << options.dp_bits);
            let fresh_seed = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(1) as u64;
            std::thread::scope(|scope| {
                for tid in 0..options.threads {
                    let (table, shards, ops, dps, done, result, failure, options) = (
                        &table, &shards, &ops, &dps, &done, &result, &failure, &options,
                    );
                    scope.spawn(move || {
                        let mut rng = SplitMix64::new(
                            fresh_seed ^ (tid as u64).wrapping_mul(0x9e3779b97f4a7c15),
                        );
                        let mut walks =
                            boxed_batch((0..BATCH).map(|_| seed::<NEG>(q, &mut rng)).collect());
                        let mut histories = boxed_batch(vec![CompactHistory::new(); BATCH]);
                        let mut cycle_scratch = Vec::new();
                        while !done.load(Ordering::Relaxed) {
                            let mut points = Vec::new();
                            let mut extra_ops = 0;
                            for _ in 0..64 {
                                if NEG {
                                    extra_ops += batch_seeded_negating(
                                        &mut walks,
                                        table,
                                        q,
                                        &mut rng,
                                        &mut histories,
                                        &mut cycle_scratch,
                                    );
                                } else {
                                    batch_seeded::<false>(&mut walks, table, q, &mut rng, None);
                                }
                                for (i, w) in walks.iter_mut().enumerate() {
                                    if w.x & mask == 0 {
                                        points.push(*w);
                                        *w = seed::<NEG>(q, &mut rng);
                                        if NEG {
                                            histories[i].clear();
                                        }
                                    } else if w.steps >= max_steps {
                                        *w = seed::<NEG>(q, &mut rng);
                                        if NEG {
                                            histories[i].clear();
                                        }
                                    }
                                }
                            }
                            ops.fetch_add((64 * BATCH) as u64 + extra_ops, Ordering::Relaxed);
                            for w in points {
                                let shard = ((w.x >> options.dp_bits) as usize) & (SHARDS - 1);
                                let mut map = shards[shard].lock().unwrap();
                                if let Some(&(y, a, b, steps)) = map.get(&w.x) {
                                    drop(map);
                                    let left = retrace_seeded::<NEG>(
                                        q,
                                        table,
                                        Point::Affine(w.x, w.y),
                                        w.a,
                                        w.b,
                                        w.steps,
                                    );
                                    let right = retrace_seeded::<NEG>(
                                        q,
                                        table,
                                        Point::Affine(w.x, y),
                                        a,
                                        b,
                                        steps,
                                    );
                                    let (Some(left), Some(right)) = (left, right) else {
                                        *failure.lock().unwrap() = Some(
                                            "seeded collision path failed exact replay".into(),
                                        );
                                        done.store(true, Ordering::Release);
                                        break;
                                    };
                                    if let Some(d) = collision(q, left, right) {
                                        *result.lock().unwrap() = Some(d);
                                        done.store(true, Ordering::Release);
                                        break;
                                    }
                                } else {
                                    map.insert(w.x, (w.y, w.a, w.b, w.steps));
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
                            "[wide-seeded] {:.1}s | {:.2} M ops/s | {} total ops | {} DPs",
                            start.elapsed().as_secs_f64(),
                            work as f64 / start.elapsed().as_secs_f64() / 1e6,
                            ops.load(Ordering::Relaxed),
                            dps.load(Ordering::Relaxed)
                        );
                        last_report = Instant::now();
                    }
                    if last_checkpoint.elapsed() >= Duration::from_secs(300) {
                        if let Some(path) = options.checkpoint {
                            if let Err(e) = write_seeded_checkpoint::<NEG>(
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
            if let Some(message) = failure.into_inner().unwrap() {
                return Err(message.into());
            }
            if let Some(path) = options.checkpoint {
                if let Err(e) = write_seeded_checkpoint::<NEG>(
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
        fn solve_inner<const NEG: bool>(q: Point, options: Options<'_>) -> crate::Result<Stats> {
            let _checkpoint_lock = crate::runtime::lock_checkpoint(options.checkpoint)?;
            if !on_curve(q) || point_mul(q, N) != Point::Infinity {
                return Err("invalid Crandall subgroup target".into());
            }
            if !(1..=30).contains(&options.dp_bits) || options.threads == 0 {
                return Err("invalid wide solver options".into());
            }
            let steps = table::<NEG>(q, options.seed);
            let shards: Vec<Shard> = (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect();
            let (previous_ops, previous_ms) =
                if let Some(path) = options.checkpoint.filter(|p| p.exists()) {
                    load_checkpoint::<NEG>(path, q, &options, &shards)?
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
                        let mut walks =
                            boxed_batch((0..BATCH).map(|_| seed::<NEG>(q, &mut rng)).collect());
                        let mut histories = boxed_batch(vec![History::new(); BATCH]);
                        let mut cycle_scratch = Vec::new();
                        let mut iteration_count = 0u64;
                        while !done.load(Ordering::Relaxed) {
                            let mut points = Vec::new();
                            let mut extra_ops = 0;
                            for _ in 0..64 {
                                let check_length = if NEG {
                                    iteration_count = iteration_count.wrapping_add(1);
                                    cycle_check_length(iteration_count)
                                } else {
                                    0
                                };
                                extra_ops += batch::<NEG>(
                                    &mut walks,
                                    steps,
                                    q,
                                    &mut rng,
                                    &mut histories,
                                    check_length,
                                    &mut cycle_scratch,
                                );
                                for (i, w) in walks.iter_mut().enumerate() {
                                    if w.x & mask == 0 {
                                        points.push((i, *w));
                                        w.steps = 0;
                                    } else if w.steps > 32 * (1u64 << options.dp_bits) {
                                        *w = seed::<NEG>(q, &mut rng);
                                        if NEG {
                                            histories[i].clear();
                                        }
                                    }
                                }
                            }
                            ops.fetch_add((64 * BATCH) as u64 + extra_ops, Ordering::Relaxed);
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
                                    walks[i] = seed::<NEG>(q, &mut rng);
                                    if NEG {
                                        histories[i].clear();
                                    }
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
                            if let Err(e) = write_checkpoint::<NEG>(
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
                if let Err(e) = write_checkpoint::<NEG>(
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
            use sha2::Digest;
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
                let table = table::<false>(q, 42);
                let mut walks = std::array::from_fn(|_| seed::<false>(q, &mut rng));
                let mut histories = boxed_batch(vec![History::new(); BATCH]);
                let mut cycle_scratch = Vec::new();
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
                batch::<false>(
                    &mut walks,
                    &constant,
                    q,
                    &mut rng,
                    &mut histories,
                    0,
                    &mut cycle_scratch,
                );
                for _ in 0..10 {
                    batch::<false>(
                        &mut walks,
                        &table,
                        q,
                        &mut rng,
                        &mut histories,
                        0,
                        &mut cycle_scratch,
                    );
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
            fn negating_walk_keeps_group_relations_and_escapes_short_cycles() {
                let q = point_mul(G, 987654321);
                let step = table::<true>(q, 42)[0];
                let constant = [step; BRANCHES];
                let mut rng = SplitMix64::new(123);
                let mut walks = std::array::from_fn(|_| seed::<true>(q, &mut rng));
                let mut histories = boxed_batch(vec![History::new(); BATCH]);
                let mut cycle_scratch = Vec::new();
                let mut escapes = 0;
                for iteration in 1..=16 {
                    escapes += batch::<true>(
                        &mut walks,
                        &constant,
                        q,
                        &mut rng,
                        &mut histories,
                        cycle_check_length(iteration),
                        &mut cycle_scratch,
                    );
                }
                assert!(
                    escapes > 0,
                    "constant additive step should expose fruitless cycles"
                );
                for w in walks {
                    assert_eq!(w.y & 1, 0);
                    assert!(on_curve(Point::Affine(w.x, w.y)));
                    assert_eq!(
                        Point::Affine(w.x, w.y),
                        point_add(point_mul(G, w.a), point_mul(q, w.b))
                    );
                }
            }
            #[test]
            fn two_cycle_escapes_to_same_point_from_either_phase() {
                let q = point_mul(G, 987654321);
                let step = table::<true>(q, 42)[0];
                let constant = [step; BRANCHES];
                let mut rng = SplitMix64::new(19);
                let advance = |from: Walk| {
                    let Point::Affine(x, y) =
                        point_add(Point::Affine(from.x, from.y), Point::Affine(step.x, step.y))
                    else {
                        panic!("unexpected identity")
                    };
                    let mut next = Walk {
                        x,
                        y,
                        a: add(from.a, step.a, N),
                        b: add(from.b, step.b, N),
                        steps: from.steps + 1,
                    };
                    canonicalize::<true>(&mut next);
                    next
                };
                let (first, second) = (0..100)
                    .find_map(|_| {
                        let first = seed::<true>(q, &mut rng);
                        let second = advance(first);
                        (first.x != second.x && advance(second).x == first.x)
                            .then_some((first, second))
                    })
                    .expect("no short cycle found");
                let mut forward = boxed_batch(vec![first; BATCH]);
                let mut reverse = boxed_batch(vec![second; BATCH]);
                forward[0] = second;
                reverse[0] = first;
                let mut forward_history = boxed_batch(vec![History::new(); BATCH]);
                let mut reverse_history = boxed_batch(vec![History::new(); BATCH]);
                let mut forward_scratch = Vec::new();
                let mut reverse_scratch = Vec::new();
                forward_history[0].push(first);
                reverse_history[0].push(second);
                batch::<true>(
                    &mut forward,
                    &constant,
                    q,
                    &mut rng,
                    &mut forward_history,
                    CYCLE_WINDOW,
                    &mut forward_scratch,
                );
                batch::<true>(
                    &mut reverse,
                    &constant,
                    q,
                    &mut rng,
                    &mut reverse_history,
                    CYCLE_WINDOW,
                    &mut reverse_scratch,
                );
                assert_eq!(
                    (forward[0].x, forward[0].y, forward[0].a, forward[0].b),
                    (reverse[0].x, reverse[0].y, reverse[0].a, reverse[0].b)
                );
                assert!(on_curve(Point::Affine(forward[0].x, forward[0].y)));
            }
            #[test]
            fn longer_cycle_waits_for_its_scheduled_check() {
                let points = [1u128, 2, 3, 4].map(|a| {
                    let Point::Affine(x, y) = point_mul(G, a) else {
                        panic!("unexpected identity")
                    };
                    let mut walk = Walk {
                        x,
                        y,
                        a,
                        b: 0,
                        steps: 0,
                    };
                    canonicalize::<true>(&mut walk);
                    walk
                });
                let mut walks = boxed_batch(vec![points[0]; BATCH]);
                let mut histories = boxed_batch(vec![History::new(); BATCH]);
                let mut cycle_scratch = Vec::new();
                for point in &points {
                    histories[0].push(*point);
                }
                assert_eq!(
                    escape_cycles(&mut walks, &mut histories, 2, &mut cycle_scratch),
                    0
                );
                assert_eq!(walks[0].x, points[0].x);
                let least = points.into_iter().min_by_key(|w| (w.x, w.y)).unwrap();
                assert_eq!(
                    escape_cycles(&mut walks, &mut histories, CYCLE_WINDOW, &mut cycle_scratch),
                    1
                );
                let escaped = walks[0];
                assert_eq!(escaped.y & 1, 0);
                assert_eq!(Point::Affine(escaped.x, escaped.y), point_mul(G, escaped.a));
                assert!(
                    escaped.a == add(least.a, least.a, N)
                        || escaped.a == sub(0, add(least.a, least.a, N), N)
                );
                assert_eq!(cycle_check_length(7), 0);
                assert_eq!(cycle_check_length(8), 2);
                assert_eq!(cycle_check_length(15), 0);
                assert_eq!(cycle_check_length(16), 2);
                assert_eq!(cycle_check_length(127), 0);
                assert_eq!(cycle_check_length(128), CYCLE_WINDOW);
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
            fn seeded_walk_replays_exact_coefficients_and_recovers_collision() {
                let d = 0x123456789abcdef01234;
                let q = point_mul(G, d);
                let table = table::<false>(q, 42);
                let (a, b) = (13, 17);
                let Point::Affine(x, y) = point_add(point_mul(G, a), point_mul(q, b)) else {
                    panic!("unexpected identity")
                };
                let initial = Walk {
                    x,
                    y,
                    a,
                    b,
                    steps: 0,
                };
                let mut seeded = boxed_batch(vec![initial; BATCH]);
                let mut tracked = boxed_batch(vec![initial; BATCH]);
                let mut rng_seeded = SplitMix64::new(7);
                let mut rng_tracked = SplitMix64::new(7);
                let mut histories = boxed_batch(vec![History::new(); BATCH]);
                let mut scratch = Vec::new();
                for _ in 0..16 {
                    batch_seeded::<false>(&mut seeded, &table, q, &mut rng_seeded, None);
                    batch::<false>(
                        &mut tracked,
                        &table,
                        q,
                        &mut rng_tracked,
                        &mut histories,
                        0,
                        &mut scratch,
                    );
                }
                let endpoint = Point::Affine(seeded[0].x, seeded[0].y);
                assert_eq!(endpoint, Point::Affine(tracked[0].x, tracked[0].y));
                assert_eq!((seeded[0].a, seeded[0].b), (a, b));
                let replay = retrace_seeded::<false>(q, &table, endpoint, a, b, 16).unwrap();
                assert_eq!((replay.a, replay.b), (tracked[0].a, tracked[0].b));
                let other_b = 29;
                let other_a = sub(
                    add(a, scalar_mul_mod(b, d), N),
                    scalar_mul_mod(other_b, d),
                    N,
                );
                let other =
                    retrace_seeded::<false>(q, &table, endpoint, other_a, other_b, 16).unwrap();
                assert_eq!(collision(q, replay, other), Some(d));
                assert!(retrace_seeded::<false>(q, &table, G, a, b, 16).is_none());
            }

            #[test]
            fn seeded_negation_replays_cycle_escapes_and_coefficients() {
                let d = 987654321;
                let q = point_mul(G, d);
                let step = table::<true>(q, 42)[0];
                let constant = [step; BRANCHES];
                let mut rng = SplitMix64::new(123);
                let mut walks = std::array::from_fn(|_| seed::<true>(q, &mut rng));
                let mut histories = boxed_batch(vec![CompactHistory::new(); BATCH]);
                let mut scratch = Vec::new();
                let mut escapes = 0;
                for _ in 0..16 {
                    escapes += batch_seeded_negating(
                        &mut walks,
                        &constant,
                        q,
                        &mut rng,
                        &mut histories,
                        &mut scratch,
                    );
                }
                assert!(escapes > 0, "constant step should expose fruitless cycles");
                let mut checked_escaped = false;
                for w in walks {
                    assert_eq!(w.y & 1, 0);
                    if w.steps <= 16 {
                        continue;
                    }
                    let replay = retrace_seeded::<true>(
                        q,
                        &constant,
                        Point::Affine(w.x, w.y),
                        w.a,
                        w.b,
                        w.steps,
                    )
                    .expect("seeded negation path did not replay");
                    assert_eq!(
                        Point::Affine(w.x, w.y),
                        point_add(point_mul(G, replay.a), point_mul(q, replay.b))
                    );
                    let other = retrace_seeded::<true>(
                        q,
                        &constant,
                        Point::Affine(w.x, w.y),
                        sub(w.a, d, N),
                        add(w.b, 1, N),
                        w.steps,
                    )
                    .expect("equivalent seed did not replay");
                    assert_eq!(collision(q, replay, other), Some(d));
                    checked_escaped = true;
                }
                assert!(checked_escaped, "no escaped path survived to replay");
            }

            #[test]
            fn seeded_negation_random_table_replays_canonical_paths() {
                let q = point_mul(G, 987654321);
                let steps = table::<true>(q, 91);
                let mut rng = SplitMix64::new(1234);
                let mut walks = std::array::from_fn(|_| seed::<true>(q, &mut rng));
                let mut histories = boxed_batch(vec![CompactHistory::new(); BATCH]);
                let mut scratch = Vec::new();
                let mut escapes = 0;
                for _ in 0..2048 {
                    escapes += batch_seeded_negating(
                        &mut walks,
                        &steps,
                        q,
                        &mut rng,
                        &mut histories,
                        &mut scratch,
                    );
                }
                assert!(escapes > 0);
                for w in walks.iter().take(8) {
                    assert_eq!(w.y & 1, 0);
                    let replay = retrace_seeded::<true>(
                        q,
                        &steps,
                        Point::Affine(w.x, w.y),
                        w.a,
                        w.b,
                        w.steps,
                    )
                    .expect("random seeded negation path did not replay");
                    assert_eq!(
                        Point::Affine(w.x, w.y),
                        point_add(point_mul(G, replay.a), point_mul(q, replay.b))
                    );
                }
            }

            #[test]
            fn compact_seeded_cycle_history_matches_full_history() {
                for period in [2u64, 4, 6, 8, 10, 12, 13] {
                    let mut full = History::new();
                    let mut compact = CompactHistory::new();
                    for step in 1..=256u64 {
                        let place = (step - 1) % period;
                        let walk = Walk {
                            x: 13 * place as u128 + 7,
                            y: 17 * place as u128 + 5,
                            a: step as u128,
                            b: (step * 3) as u128,
                            steps: step,
                        };
                        let expected = seeded_cycle_candidate(walk, &full).map(|w| (w.x, w.y));
                        let actual = seeded_cycle_candidate_compact(walk, &compact)
                            .map(|point| (point.x, point.y));
                        assert_eq!(actual, expected, "period={period}, step={step}");
                        full.push(walk);
                        compact.push(CyclePoint {
                            x: walk.x,
                            y: walk.y,
                        });
                    }
                }
            }

            #[test]
            fn seeded_negation_checkpoint_has_separate_checked_identity() {
                let path = std::env::temp_dir().join(format!(
                    "{}-seeded-neg-checkpoint-{}.bin",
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
                let mut rng = SplitMix64::new(7);
                let table = table::<true>(q, options.seed);
                let mut walks = std::array::from_fn(|_| seed::<true>(q, &mut rng));
                let mut histories = boxed_batch(vec![CompactHistory::new(); BATCH]);
                let mut scratch = Vec::new();
                for _ in 0..16 {
                    batch_seeded_negating(
                        &mut walks,
                        &table,
                        q,
                        &mut rng,
                        &mut histories,
                        &mut scratch,
                    );
                }
                let w = *walks.iter().find(|w| w.x & 1 == 0 && w.steps > 0).unwrap();
                let shards: Vec<SeededShard> =
                    (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect();
                let index = ((w.x >> 1) as usize) & (SHARDS - 1);
                shards[index]
                    .lock()
                    .unwrap()
                    .insert(w.x, (w.y, w.a, w.b, w.steps));
                write_seeded_checkpoint::<true>(&path, q, &options, &shards, 123, 456).unwrap();
                let restored: Vec<SeededShard> =
                    (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect();
                assert_eq!(
                    load_seeded_checkpoint::<true>(&path, q, &options, &restored).unwrap(),
                    (123, 456)
                );
                assert_eq!(
                    restored[index].lock().unwrap().get(&w.x),
                    Some(&(w.y, w.a, w.b, w.steps))
                );
                let replay =
                    retrace_seeded::<true>(q, &table, Point::Affine(w.x, w.y), w.a, w.b, w.steps)
                        .expect("restored seeded negation endpoint did not replay");
                assert_eq!(
                    Point::Affine(w.x, w.y),
                    point_add(point_mul(G, replay.a), point_mul(q, replay.b))
                );
                assert!(load_seeded_checkpoint::<false>(&path, q, &options, &restored).is_err());
                fs::remove_file(path).unwrap();
            }

            #[test]
            fn seeded_checkpoint_is_separate_and_rejects_invalid_records() {
                let path = std::env::temp_dir().join(format!(
                    "{}-seeded-checkpoint-{}.bin",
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
                let table = table::<false>(q, options.seed);
                let mut rng = SplitMix64::new(7);
                let (first_seed, endpoint) = loop {
                    let w = seed::<false>(q, &mut rng);
                    let t = table[branch(w.x, w.y)];
                    if let Point::Affine(x, y) =
                        point_add(Point::Affine(w.x, w.y), Point::Affine(t.x, t.y))
                    {
                        if x & 1 == 0 {
                            break (w, Point::Affine(x, y));
                        }
                    }
                };
                let Point::Affine(x, y) = endpoint else {
                    panic!()
                };
                let shards: Vec<SeededShard> =
                    (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect();
                let index = ((x >> 1) as usize) & (SHARDS - 1);
                shards[index]
                    .lock()
                    .unwrap()
                    .insert(x, (y, first_seed.a, first_seed.b, 1));
                let zero_step = loop {
                    let w = seed::<false>(q, &mut rng);
                    if w.x & 1 == 0 && w.x != x {
                        break w;
                    }
                };
                let zero_index = ((zero_step.x >> 1) as usize) & (SHARDS - 1);
                shards[zero_index]
                    .lock()
                    .unwrap()
                    .insert(zero_step.x, (zero_step.y, zero_step.a, zero_step.b, 0));
                write_seeded_checkpoint::<false>(&path, q, &options, &shards, 123456, 789).unwrap();
                let restored: Vec<SeededShard> =
                    (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect();
                assert_eq!(
                    load_seeded_checkpoint::<false>(&path, q, &options, &restored).unwrap(),
                    (123456, 789)
                );
                assert_eq!(
                    restored[index].lock().unwrap().get(&x),
                    Some(&(y, first_seed.a, first_seed.b, 1))
                );
                assert_eq!(
                    restored[zero_index].lock().unwrap().get(&zero_step.x),
                    Some(&(zero_step.y, zero_step.a, zero_step.b, 0))
                );
                assert!(load_seeded_checkpoint::<false>(&path, G, &options, &restored).is_err());
                let ordinary: Vec<Shard> =
                    (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect();
                assert!(load_checkpoint::<false>(&path, q, &options, &ordinary).is_err());
                let mut bytes = fs::read(&path).unwrap();
                let original = bytes.clone();
                bytes[168..184].copy_from_slice(&(65u128).to_le_bytes());
                fs::write(&path, &bytes).unwrap();
                let empty: Vec<SeededShard> =
                    (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect();
                assert!(load_seeded_checkpoint::<false>(&path, q, &options, &empty).is_err());
                let end = bytes.len() - 32;
                let digest = sha2::Sha256::digest(&bytes[..end]);
                bytes[end..].copy_from_slice(&digest);
                fs::write(&path, &bytes).unwrap();
                assert!(load_seeded_checkpoint::<false>(&path, q, &options, &empty).is_err());
                bytes = original;
                bytes.pop();
                fs::write(&path, bytes).unwrap();
                assert!(load_seeded_checkpoint::<false>(&path, q, &options, &empty).is_err());
                fs::remove_file(path).unwrap();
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
                    let w = seed::<false>(q, &mut rng);
                    if w.x & 1 == 0 {
                        break w;
                    }
                };
                let index = ((w.x >> 1) as usize) & (SHARDS - 1);
                shards[index].lock().unwrap().insert(w.x, (w.y, w.a, w.b));
                write_checkpoint::<false>(&path, q, &options, &shards, 123456, 789).unwrap();
                let restored: Vec<Shard> =
                    (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect();
                assert_eq!(
                    load_checkpoint::<false>(&path, q, &options, &restored).unwrap(),
                    (123456, 789)
                );
                assert_eq!(
                    restored[index].lock().unwrap().get(&w.x),
                    Some(&(w.y, w.a, w.b))
                );
                assert!(load_checkpoint::<false>(&path, G, &options, &restored).is_err());
                assert!(load_checkpoint::<true>(&path, q, &options, &restored).is_err());
                let neg_shards: Vec<Shard> =
                    (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect();
                let neg = loop {
                    let w = seed::<true>(q, &mut rng);
                    if w.x & 1 == 0 {
                        break w;
                    }
                };
                let neg_index = ((neg.x >> 1) as usize) & (SHARDS - 1);
                neg_shards[neg_index]
                    .lock()
                    .unwrap()
                    .insert(neg.x, (neg.y, neg.a, neg.b));
                write_checkpoint::<true>(&path, q, &options, &neg_shards, 45, 67).unwrap();
                assert_eq!(
                    load_checkpoint::<true>(&path, q, &options, &restored).unwrap(),
                    (45, 67)
                );
                assert!(load_checkpoint::<false>(&path, q, &options, &restored).is_err());
                let mut old_magic = fs::read(&path).unwrap();
                old_magic[7] = 1;
                fs::write(&path, old_magic).unwrap();
                assert!(load_checkpoint::<true>(&path, q, &options, &restored).is_err());
                write_checkpoint::<true>(&path, q, &options, &neg_shards, 45, 67).unwrap();
                let mut bytes = fs::read(&path).unwrap();
                bytes.pop();
                fs::write(&path, bytes).unwrap();
                assert!(load_checkpoint::<true>(&path, q, &options, &restored).is_err());
                fs::remove_file(path).unwrap();
            }
        }
    };
}
