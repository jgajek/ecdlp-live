# SS-192 selected-field quadratic unit pilot

The published v0.7.77 Windows CPU executable (SHA-256 `D48F80797269CDEA66FD65F7DD0D5C3D29C62F3C29198120E9237C4FDFCDED95`) collected quadratic-only relations on the selected SS-192 polynomial with the ordinary factor base through 100,000. The exact polynomial and base are embedded in the archived journal. Collection used `--radius 16384 --b-max 16384 --large-primes 0 --rows 100000 --seconds 600` and completed all **536,887,296** grid positions. It retained **10** rows. Native `verify-relations` and the independent `scripts/audit_relations.py` both accepted the complete journal.

This yield is insufficient to establish the quadratic unit class. The attempted `unit-class` system had 98 equations, 10 variables and 128 terms; its released fallback then stopped at the former two-limb width gate. The accompanying code change extends that fallback to all nine limb widths already handled by native sparse linear algebra. Running the new release-mode executable on this exact journal traversed that path and exhausted Wiedemann attempts without a verified result.

A second selected-field quadratic-only pilot covered **33,558,528** positions with `--radius 4096 --b-max 4096 --large-primes 2 --large-prime-bound 100000000 --rows 100000 --seconds 600`. It retained **534** rows, all accepted by native replay and the independent auditor. The raw ideal-incidence counts were four rows without above-base ideals, 48 with one and 482 with two. Only two above-base `(side, prime, root)` ideals occurred in multiple rows; iterative singleton removal left just the four no-large-prime rows. This raw 2-core omits Frobenius folding and unit/equation normalization, so it is not a certified log-rank result. The unit-class command built 2,852 equations over 534 variables and exhausted Wiedemann attempts without a verified result. Exhaustion does not prove inconsistency or full rank.

The width change does not manufacture a unit witness or make either journal sufficient. A larger relation strategy is required before SS-192 field logs can be certified.

The [pure-smooth journal archive](selected-units-grid16384.zip) is SHA-256 `7C85A31C088D46189C49B7FC3957AE848DE3D1F1F071B7C4D280F0B9999EA396`. The [two-large-prime archive](selected-units-grid4096-lp100m.zip) is SHA-256 `7090E5371D89EFA5227AF4A2D52A79CC28A1B24F4884F3A56A8E8A718AFAC5DB`. To check them independently, expand each archive into a fresh directory and run the commands below for each journal:

```powershell
python scripts/audit_relations.py path/to/journal
./ecdlp.exe sieve verify-relations path/to/journal
```

This is precomputation diagnostics, **not** a signed curve solve or a solve-time benchmark.
