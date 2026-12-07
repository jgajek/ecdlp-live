# Shared GPU jobs: development status

The development build has a shared job format and durable collision store. **Network workers, authentication, device orchestration and persistent GPU sessions are not implemented yet.** These commands prepare and inspect data; they do not turn separate GPU solvers into a working multi-host cluster. This is an intermediate stage toward that requirement.

## Prepare a job

```powershell
./ecdlp.exe cluster prepare --curve ecdlp-80 --handle YOUR_HANDLE --dp-bits 22 --directory cluster-job
./ecdlp.exe cluster status --directory cluster-job
```

Preparation verifies the signed daily beacon, derives the original target, constructs the exact CUDA transition table, and saves `job.json`. It refuses to overwrite an existing job. The coordinator can be built without CUDA or NVIDIA hardware. Current jobs use the seven existing CUDA curves: ECDLP-36/52/64/80/96 and SS-36/52. Larger GPU engines remain development work. No command in this module submits a proof.

For an offline fixture, add `--date 2026-12-06 --beacon fixtures/beacon-2026-12-06.json`. The directory contains the manifest, `points.log`, and operating-system lock files. Keep the manifest with the journal. Status replays the journal and can repair an incomplete final append; it requires exclusive access and can take time for a large job.

Every job binds its engine/version, normalized kernel-source SHA-256, curve, signed beacon, handle, creation time, seed, distinguished-point rule, original compressed target, exact 64-entry jump table and arithmetic parameters. Workers must verify the same identity before contributing. The initial engine has no automorphism quotient. Windows CRLF and Unix LF checkouts produce the same source fingerprint.

## Storage and acknowledgement rules

The coordinator uses a shared hash table indexed by both point coordinates. A useful match can come from different worker identities. Candidate scalars undergo the original-group `dG = Q` check; proof construction verifies the signed beacon, derived target and handle-bound signature again. Replaying a journal can recover the same solution. An existing proof is verified and preserved byte for byte. The reported proof time conservatively includes all wall time since job creation, including downtime; operation counts are worker-reported telemetry.

Endpoints use the production kernel's 48-byte representation: twelve little-endian 32-bit words for `(x, y, a, b)`. Coordinates are reduced Montgomery residues with radix `2^96`; coefficients are ordinary integers modulo the subgroup order. The coordinator checks ranges, the curve equation and the distinguished-point mask using allocation-free fixed-width arithmetic. It does not perform a scalar multiplication to establish every endpoint's coefficient relation. The initial local import therefore accepts **trusted worker output**; independent hardware self-tests and final scalar/proof verification remain necessary. This format is not an untrusted-worker verification scheme.

`cluster ingest --directory cluster-job --batch batch.bin` is a development-only local transport. A batch is at most 8192 records and contains, in order:

| Bytes | Meaning |
| ---: | --- |
| 32 | Exact binary job SHA-256. |
| 16 | Nonzero worker identity; each independent stream needs its own identity. |
| 8 | Little-endian sequence number, starting at one. |
| 8 | Little-endian operation-count increment. |
| 4 | Little-endian record count, zero to 8192. |
| 48 per record | Endpoint representation above. |

Each worker may have one unacknowledged batch. Save the identical batch until its acknowledgement arrives. Retrying that worker's last acknowledged sequence with identical content returns the original durable acknowledgement without adding points or operations again. Conflicting content, skipped sequences and older sequences are rejected. At most 1024 worker streams are accepted per job.

Each journal frame has a SHA-256 checksum for its length header and a separate SHA-256 over the job ID and payload. These are corruption checks, **not network authentication**. Both checksums are checked during replay. A complete damaged frame fails closed; only an incomplete final frame is truncated. A partial initial header can be completed if its bytes match the expected job header. ACK generation follows file `sync_all`; a write error poisons that open writer until it is closed and replayed. Exclusive OS locks prevent simultaneous writers. Filesystem/device durability still depends on the operating system and storage; tests simulate process crashes and partial writes, not power failure.

Defaults allow one million unique points and a 1 GiB journal. `--max-points` and `--max-journal-bytes` are independent hard record/disk limits. Batches that exceed either limit are rejected before acknowledgement or mutation. The point table is in RAM; these limits are not a byte-accurate RAM limiter. Large settings require enough physical memory. Repeated points and worker metadata still consume journal space. Journal compaction, partitioning and high-volume measurements remain work before making large-cluster capacity claims.

## Validation

Tests cover a constructed collision contributed by two workers, ACK loss/retry, replay/restart, wrong job identities, invalid endpoints, conflicting/skipped sequences, resource limits, damaged checksums, interrupted appends and write failure. The CUDA-feature suite also executes two independent instances of the actual C++/CUDA walk kernel on the CPU against a signed historical daily target, requires a cross-worker collision, saves a verified proof, then replays and preserves that proof. This tests shared mathematical work and storage, not NVIDIA execution or network throughput.

The fixed-width endpoint validator is compared against independent BigUint arithmetic over all seven current GPU curves, including malformed coordinates and coefficients. Real NVIDIA hardware measurements and multi-host failure tests are still required.
