# Native characteristic-three QPA, December 24, 2026

This is an actual signed-curve workstation validation of the optional native
characteristic-three QPA backend. The machine is Windows 11 x64 with an Intel
Core i9-14900K (24 cores, 32 logical processors) and an RTX 4090. QPA uses
the CPU; the scheduled P96 public-table CUDA build ran at the same time.

The Windows CI candidate was built from PR head
`516408bd3a6333445a9160fd41888721dc4a4122` through GitHub's test merge
`ce6712dec5a6fbe8143b8a8a4244bfc726299324`. Its ZIP SHA-256 is
`2872fee475e5659a687a5306dc4d3eb4602892dac88de1ec620d4d21867a3ea3`;
the executable SHA-256 is
`631bd73ffc4cea8a4dd4e1ad58578aaa4f99596e97655111ce7f24a501838b08`.
This is a CI candidate, not a tagged release. The credited MIT source is in
[`third_party/gevermann`](../../third_party/gevermann).

## Char3-97

The checked [one-time preparation wrapper](prepare.ps1) used 12 CPU threads.
Its [result](char3-97.result.json) records a **174.374 s** public factor-base
preparation and a 1,773,492-byte table. The [native log](char3-97.stdout.log)
reports all 44,400 matrix equations and 1,000 fresh relations verified.
The table and generator-log SHA-256 values are in the result. This public
precomputation is reusable for future signed targets and is separate from the
online solve timer.

The original December 24 signed round 35089012 was solved on that prepared
table in **3.422 s** of client-reported compute, using 12 CPU threads. The
[saved proof](char3-97-2026-12-24-jgajek.json) has SHA-256
`5b7a362c416d03f7b2d732bb7015b4a3dcb168256abcc18d6204191dc37dd655`.
Both the QPA candidate and the independent released v0.7.93 verifier accepted
its beacon, derived public key and handle-bound signature. The site accepted
[proof #3935](https://ecdlp.live/proof/3935) as daily rank 1 and first blood,
but not an all-time record. The [public site bundle](char3-97-site-bundle.json)
has SHA-256 `225c92fe52eadb1c8d567b057e6cf21852b3f504764710a1cce2120bbd79bab6`
and identifies the same curve, handle, round, signature and proof ID. The
site-reported `solveMs` is its separate midnight-to-arrival clock and must not
be compared with the 3.422 s client compute timer.

This is one complete signed target, not a matched algorithm comparison or a
prediction of future QPA runtimes. No GPU QPA implementation was tested.

## Char3-163

The same 12-thread [preparation wrapper](prepare.ps1) built the 3,547,252-byte
[factor base](char3-163.result.json) in **1,139.988 s** of native preparation.
Its [log](char3-163.stdout.log) records 118,524 Block Wiedemann sparse
matrix-vector products, followed by verification of all 88,743 original matrix
equations and 1,000 fresh relations. The generator-log cache and table hashes
are in the result. This setup is public and reusable across daily targets.

The final green, license-complete CI package from PR head
`6759b8479fdb2dfdb6755262737968e976ed67b2` solved the original signed
December 24 char3-163 round 35089012 in **14.499 s** of client compute with 12
CPU threads. That ZIP has SHA-256
`c977c9567f4ecd7e16025d937faad77f3bbbe92f69d985abd7f0d94a0f87e369`;
its executable has SHA-256
`2f0299eeefc7f89099ba6278a67de82255bbd2978c37a293f400ddfecb26c6f0`.
The [saved proof](char3-163-2026-12-24-jgajek.json) has SHA-256
`82a4423cc1d1008e1dc990353340fd0e3909f2c402d02c5375d2be4250405ffe`.
The candidate and released v0.7.93 verifier both accepted it. The site
accepted [proof #3936](https://ecdlp.live/proof/3936) as daily rank 1 and
first blood, not an all-time record. Its [public bundle](char3-163-site-bundle.json)
has SHA-256 `66cb63e14c258a36f87d80353304fd975dd542203732167e12ee7d960009b5a1`
and matches the saved proof's round, handle, signature and 14,499 ms compute
field. The site's separate midnight-to-arrival time was 61,344.973 s.

The current all-time leaderboard entries at 17:00 UTC were 3.033 s for
char3-97 and 19.477 s for char3-163, both credited to gunnar. Those are site
midnight-to-arrival times, not directly comparable with our local compute
timers. Our late-day submissions do not displace them. The char3-163 record
bundle self-reports 15.331 s of compute, so the 14.499 s local solve suggests
that a prearmed midnight run is worth testing; one target does not establish a
reliable future latency.
