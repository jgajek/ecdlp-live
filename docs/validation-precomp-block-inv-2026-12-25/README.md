# Cooperative public-table inversion: signed and device controls

On the Windows 11 RTX 4090 workstation, the release-mode candidate (SHA-256 `03C04C730F0C07DFC65872962193EBA3CFF81511E465C8FF183665B647556000`) built a 2¹²-endpoint ECDLP-36 public table with the ordinary kernel, then reloaded that same verified table with `ECDLP_CUDA_PRECOMP_BLOCK_INV=1`. The table SHA-256 remained `6139B6BB2334CB2AE6B215DBBC2C54D26CE2633F6586191964E7FAD9E241EBAE`. Both modes solved the same archived, signed December 24 target for the same handle. The native `verify` command and `python scripts/audit_ecdsa.py` accepted [the ordinary proof](generic/proof.json) and [the cooperative proof](cooperative/proof.json); the signatures were identical. The reverse control built a tiny P96 table with cooperative inversion and specialized P96 arithmetic, then reloaded its unchanged hash (`54D429B79A5C99783C32E3CA57650BA90064ECE097D52AD77DEAA5275E25D288`) under the generic kernel. The [run summary](summary.json) records both cache directions and timings. The reproducible control is [test_cuda_precomp_block_inv.ps1](../../scripts/test_cuda_precomp_block_inv.ps1) with a CUDA binary, signed beacon, handle and fresh output directory.

The follow-up [P96 preparation comparison](../../scripts/compare_cuda_p96_precomp.ps1)
uses four independent builds in ordinary/cooperative/cooperative/ordinary order
at one table geometry. Each completed cache is reloaded with the opposite
kernel and checked by the native cache verifier. The `table_build_seconds`
field excludes kernel compilation, cache serialization and verification;
`preparation_seconds` retains those costs. Run the comparison only on an idle
GPU and keep its output under validation until measured. It produces no signed
curve solve and cannot establish an online speedup by itself.

The workstation's device test additionally compared three-step precomputation walks against independent CPU point arithmetic for ECDLP-36 and ECDLP-96, ordinary and exceptional additions, and both generic and specialized P96 reduction. The default and cooperative kernels matched those CPU states exactly. NVRTC compilation passed for both cooperative variants.

This is a correctness and cache-compatibility control. The 36-bit online searches took only milliseconds; their wall times include different table-build and reload work and are not a useful performance comparison. No full-size P96 table or signed ECDLP-96 prepared solve was completed here. The active daily ECDLP-96 search kept its previous executable and checkpoint throughout this validation.
