# Characteristic-three QPA source attribution

The files in `char3/` are copied without modification from
[`gevermann/ecdlp-live-toolkit`](https://github.com/gevermann/ecdlp-live-toolkit/tree/7f046cb43e0ee8781ef7ef40f884f5c9a0c8c0c2/solvers/char3),
commit `7f046cb43e0ee8781ef7ef40f884f5c9a0c8c0c2`, by gevermann. The
original project's [MIT license](LICENSE) is preserved here. Its QPA solver,
factor-base precomputation, tests, and documentation remain attributed to
their author. Any local bridge or integration code will be identified
separately.

The intended integration is a statically linked component of the native
`ecdlp` executable. Original-curve scalar verification and the existing
signed-proof pipeline remain mandatory before any result can be submitted.
