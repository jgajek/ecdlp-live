# Unreleased

## CUDA PTX walk arithmetic

[Jeff Kesner (`jok2000ca`)](https://github.com/jok2000ca) authored the six original commits in [PR #355](https://github.com/jgajek/ecdlp-live/pull/355). His contribution adds branch-free PTX field addition and subtraction, carry-chain Montgomery multiplication, a dedicated Montgomery square, differential arithmetic tests, and an opt-in two-batch L2 walk kernel. The pull request was merged with a merge commit, retaining Jeff's commit authorship in Git history. Follow-up formatting and Clippy fixes were applied separately.

The CUDA feature suite passed 427 local tests; five hardware-only tests were ignored. The contributor's ECDLP-96 throughput figures have not been independently reproduced by this repository's CI, which does not run on NVIDIA hardware.
