# Characteristic-three QPA source attribution

The files in `char3/` were imported from
[`gevermann/ecdlp-live-toolkit`](https://github.com/gevermann/ecdlp-live-toolkit/tree/7f046cb43e0ee8781ef7ef40f884f5c9a0c8c0c2/solvers/char3),
commit `7f046cb43e0ee8781ef7ef40f884f5c9a0c8c0c2`, by gevermann. The
original project's [MIT license](LICENSE) is preserved here. Its QPA solver,
factor-base precomputation, tests, and documentation remain attributed to
their author. The original imported bytes are preserved in commit `7e3508b`.
One local portability change moves the worker-pool guard in
`char3/block_wiedemann.hpp` from a templated lambda to namespace scope; it
fixes an unresolved destructor symbol with Clang 20 targeting MSVC without
changing the worker lifecycle. The local bridge and Rust integration are
identified separately.

The intended integration is a statically linked component of the native
`ecdlp` executable. Original-curve scalar verification and the existing
signed-proof pipeline remain mandatory before any result can be submitted.
