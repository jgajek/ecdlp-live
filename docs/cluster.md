# Shared GPU jobs

A cluster lets several GPUs work on the same puzzle. **Workers** do the calculations. A **coordinator** remembers selected points from every worker, checks when paths meet, and saves the final verified proof. Workers make outbound connections, so they need to reach only the coordinator.

The development build includes native TLS authentication, multiple device streams per worker process, durable batch replay and persistent per-job GPU contexts. The network workflow is tested with the production GPU arithmetic running on CPUs; real NVIDIA execution, multi-machine measurements and large-cluster capacity remain to be verified. It currently supports seven curves, not all eighteen. Daily rollover/prewarming across different jobs, journal compaction and native sieve algorithms are still development work.

## Quick setup: one saved profile per machine

Use the same development version on every machine. The coordinator needs the ordinary CPU executable; GPU workers need the CUDA executable, compatible NVIDIA drivers and CUDA Toolkit 12.x. Run `cuda-check --device 0` on each GPU machine first. No Python, OpenSSL command line, certificate service or additional runtime is required for normal cluster operations.

On the coordinator, use the IP address or DNS name that workers can reach. Do not include a protocol, port or brackets in `--host`; IPv6 addresses are supplied bare. The generated server certificate pins this host. Setup does not open a firewall, provision machines or start background services.

```powershell
./ecdlp.exe cluster init --handle YOUR_HANDLE --host 192.168.1.10 --workers workstation1,workstation2
./ecdlp.exe cluster start --config cluster/cluster.json
```

`init` selects today's UTC `ecdlp-80` job by default, verifies the signed beacon, chooses the curve's recommended distinguished-point spacing, and creates everything needed:

| Location | Contents |
| --- | --- |
| `cluster/cluster.json` | Coordinator launch settings and authenticated status settings. |
| `cluster/job/` | Exact puzzle manifest, durable point journal, and eventual `proof.json`. |
| `cluster/tls/` | Private authority and server identity; keep on the coordinator. |
| `cluster/workers/NAME/` | Only that worker's credentials and its ready-to-run `cluster.json`. |

Copy each worker's own folder to its machine, place the CUDA executable alongside its `cluster.json`, and open a terminal there:

```powershell
./ecdlp.exe cluster start
./ecdlp.exe cluster check
```

Run `check` in another terminal while the search runs. The coordinator can use `cluster check --config cluster/cluster.json`. Workers initiate outbound connections to TCP port 7638; allow the chosen port through the coordinator's firewall on the intended network. Setup explicitly configures the coordinator to listen on all IPv4 interfaces. Use `--listen-ip 127.0.0.1 --host localhost` for a local practice run; use `--listen-ip ::` when listening on IPv6. For another port, add `--port 9000` at setup: both roles receive that setting automatically.

Use `cluster start --devices 0,1` for multiple GPUs in one worker process, `--seconds 3600` for a one-hour run, or `--replay-only` to retry saved pending work without starting a GPU. A coordinator's `--seconds` limits its own runtime. These overrides apply to that invocation; they do not rewrite the profile. To save device selection or tuning, edit the worker's JSON settings while it is stopped. Profiles include all worker limits and coordinator connection limits. Unknown fields, unsupported profile versions, invalid resource limits and inconsistent coordinator job identities are rejected. Treat profiles and credential files as trusted local configuration.

Every relative path is resolved from the configuration file's own directory, independent of the terminal's current folder. `--config PATH` can select a profile from anywhere. Copying a fresh worker folder therefore preserves its TLS and job settings without copying job IDs into commands. Give every independently running machine a separate named worker folder; do not clone an active worker's saved state onto another machine. The coordinator keeps its original worker folders for its status credential, even after sending copies to workers.

Repeat the same `start` command after a stop or crash. Do not run `init` again to resume: it refuses an existing output directory and never replaces keys or progress. Beacon acquisition and puzzle validation complete before creating output, so a network or beacon error can be retried with the same command. Setup writes the coordinator profile last; an interrupted setup may leave partial files, which must not be used as a completed bundle. Inspect/preserve those files and choose a fresh directory for another setup attempt. A failed setup never starts a coordinator.

Jobs remain pinned to their original UTC day. For a new day or a different puzzle, choose a new directory, for example `--directory cluster-next --curve ecdlp-64`, then distribute its new worker folders. This explicit setup does not schedule daily cluster rollover. Profiles use the existing TLS, journal, locks and pending-batch recovery engines; they do not weaken their checks.

## Practice locally without GPUs or live submissions

From an extracted release or the repository, create a small historical job using the included signed beacon:

```powershell
./ecdlp.exe cluster init --directory cluster-practice --host localhost --listen-ip 127.0.0.1 --handle YOUR_HANDLE --curve ecdlp-36 --workers practice1,practice2 --date 2026-12-06 --beacon fixtures/beacon-2026-12-06.json
./ecdlp.exe cluster start --config cluster-practice/cluster.json
```

In two other terminals, start these workers. `cpu-check` runs the production GPU arithmetic on the CPU for diagnostic purposes; it is not a competitive CPU solver.

```powershell
./ecdlp.exe cluster start --config cluster-practice/workers/practice1/cluster.json --backend cpu-check --seconds 30
./ecdlp.exe cluster start --config cluster-practice/workers/practice2/cluster.json --backend cpu-check --seconds 30
```

Check with `cluster check --config cluster-practice/cluster.json`. When solved, verify `cluster-practice/job/proof.json`. Nothing in this workflow submits a proof. To inspect the journal while the coordinator is stopped, use `cluster status --directory cluster-practice/job`.

## Advanced: separate job and TLS setup

The following lower-level commands remain available for existing deployments and custom directory layouts. New setups can use the saved-profile workflow above.

### Prepare a job

```powershell
./ecdlp.exe cluster prepare --curve ecdlp-80 --handle YOUR_HANDLE --dp-bits 22 --directory cluster-job
./ecdlp.exe cluster status --directory cluster-job
```

Preparation verifies the signed daily beacon, derives the original target, constructs the exact CUDA transition table, and saves `job.json`. It refuses to overwrite an existing job. The coordinator can be built without CUDA or NVIDIA hardware. Current jobs use the seven existing CUDA curves: ECDLP-36/52/64/80/96 and SS-36/52. Larger GPU engines remain development work. No command in this module submits a proof.

For an offline fixture, add `--date 2026-12-06 --beacon fixtures/beacon-2026-12-06.json`. The directory contains the manifest, `points.log`, and operating-system lock files. Keep the manifest with the journal. Status replays the journal and can repair an incomplete final append; it requires exclusive access and can take time for a large job.

Every job binds its engine/version, normalized kernel-source SHA-256, curve, signed beacon, handle, creation time, seed, distinguished-point rule, original compressed target, exact 64-entry jump table and arithmetic parameters. Workers must verify the same identity before contributing. The initial engine has no automorphism quotient. Windows CRLF and Unix LF checkouts produce the same source fingerprint.

## Connect your machines

Use a CPU or CUDA executable for the coordinator, and the CUDA executable on each NVIDIA worker. For a local network example, suppose the coordinator's address is `192.168.1.10`. Replace that address with your own reachable DNS name or IP address throughout.

On the coordinator:

```powershell
./ecdlp.exe cluster tls-init --directory cluster-tls --server-name 192.168.1.10 --workers workstation1,workstation2
./ecdlp.exe cluster prepare --curve ecdlp-80 --handle YOUR_HANDLE --dp-bits 22 --directory cluster-job
./ecdlp.exe cluster serve --directory cluster-job --tls cluster-tls/server --listen 0.0.0.0:7638
```

`tls-init` creates a private certificate authority, a server identity, and one identity folder per named worker. It refuses to overwrite an existing directory. Copy **only** `cluster-tls/workstation1/` to the first worker and `cluster-tls/workstation2/` to the second. Keep the root `ca.key` and server identity on the coordinator. Worker names use ASCII letters, digits and underscores, up to 32 characters, and must be unique ignoring case; `server` and Windows device names such as `CON` and `LPT1` are reserved. Leaf certificates last one year; recreate identities and update the machines when rotating the authority. The tool does not provision cloud machines or change firewall rules.

For a certificate replacement within an unfinished job, drain pending batches with the old identity first, then use a new worker-state directory for the new certificate. Keep the coordinator's job and journal. Saved worker state deliberately rejects a different certificate rather than silently taking over its stream.

The prepare output includes a 64-character `job_id`. Keep that exact value: it prevents a worker from silently joining a different job. On a worker, with its identity folder copied to `worker-tls/`:

```powershell
./ecdlp.exe cuda-devices
./ecdlp.exe cluster worker --connect 192.168.1.10:7638 --server-name 192.168.1.10 --tls worker-tls --job-id JOB_ID --devices 0 --seconds 86400
```

`cuda-devices` lists device indices, names, compute capabilities and memory without creating search contexts. Use `--devices 0,1` for two GPUs in one process. Up to sixteen distinct indices are accepted; each device has an independent stream, state file and context. Device arithmetic and point invariants are checked before searching. The context, compiled kernels and device buffers persist across batches and connection retries. Persistent contexts do not yet follow a new daily job automatically.

Both sides require TLS 1.3 and certificates from the private authority. The server certificate must match `--server-name`; this name is separate from the address/port supplied to `--connect`. Each stream's identifier binds its certificate and a random, saved stream identity. A second connection claiming an already-active stream waits for the earlier connection to close. Unauthenticated clients, server-only certificates used as workers, and identities issued by a different authority are rejected. The default coordinator bind address is loopback; remote access requires explicitly choosing a reachable listen address as above.

For live progress from an authorized machine:

```powershell
./ecdlp.exe cluster remote-status --connect 192.168.1.10:7638 --server-name 192.168.1.10 --tls worker-tls --job-id JOB_ID
```

`cluster status --directory cluster-job` is the offline journal inspector and requires the coordinator to be stopped. `remote-status` reads authenticated live metrics without contributing mathematical work. The coordinator also writes `server-ready.json` when listening and `server-status.json` on graceful shutdown.

## Stop, resume and retry

Use Ctrl+C for a graceful stop. Unix services can also send SIGTERM. A coordinator can use `--max-seconds N` or `--stop-file PATH`; creating that file requests a graceful shutdown. Every connection and frame has a wall-time bound, including a peer sending bytes slowly. The default limit is 64 simultaneous connections, adjustable with `--max-connections` (1–256).

Keep `job.json`, `points.log`, worker identity files and `worker-state/`. Restarting the same commands retains acknowledged progress. Workers reconnect after temporary transport failures. Identity, job and acknowledgement mismatches stop work rather than accept inconsistent state. A rejected storage-budget batch remains saved; raise the coordinator's limits in its manifest while stopped, restart it, and resume the worker.

A worker saves its full pending batch and checksum before sending anything, then clears it only after a matching durable acknowledgement. State lives under `worker-state/JOB_ID/device-N/`. Abrupt interruption can lose active walk steps and queued endpoints that were not yet durably sent, just as a local checkpoint can lose work since its last save. A saved in-flight batch survives process crashes. To replay only that batch without starting a GPU:

```powershell
./ecdlp.exe cluster worker --connect 192.168.1.10:7638 --server-name 192.168.1.10 --tls worker-tls --job-id JOB_ID --devices 0 --replay-only
```

A worker flushes after reaching 256 endpoints or approximately 100 ms of search; a single kernel launch can produce more. `--flush-ms 1..1000` tunes that interval. Large GPU output is split into bounded batches. Computation overlaps upload through a two-batch queue, then pauses when that queue fills; only the uploader's pending batch is durably in flight. `--seconds` is a cooperative per-device budget; an in-flight kernel, checkpoint write or bounded network operation can extend shutdown. Operation counts are reported by the worker, and active walk state is reseeded after a process restart. The coordinator checks the final answer in the original curve before saving `proof.json`. Verify and submit it explicitly with the usual commands; no cluster command submits automatically.

## Try the network workflow without a GPU

The diagnostic `--backend cpu-check` runs the exact production GPU arithmetic on the CPU. It is intended for correctness and transport tests, not competitive CPU solving. A CPU build includes this diagnostic backend. For a quick offline test, prepare `ecdlp-36` with `--dp-bits 4 --date 2026-12-06 --beacon fixtures/beacon-2026-12-06.json`, use certificates for `localhost`, and bind the coordinator to `127.0.0.1:7638`. Start two worker processes with different identity folders/state directories and `--backend cpu-check --seconds 30`. They share the same point store and can produce a locally verified historical proof.

`python scripts/test_cluster.py --binary PATH_TO_EXECUTABLE -v` automates this workflow without submitting anything. It also tests copied worker profiles, starting/status/resuming without connection flags, strict configuration checks, certificate roles, wrong authorities, oversized frames, stream leases, hard coordinator crashes, an actual worker killed while an acknowledgement is withheld, exact pending-batch replay, multiple device streams and graceful shutdown of idle connections. Python's independent TLS and ECDSA implementations check interoperability and the resulting proof. No test installs a service or starts cloud resources.

On the RTX workstation, use the CUDA executable and Python 3.10+ to exercise two actual GPU worker processes on device zero:

```powershell
python scripts/test_cluster.py --binary ./ecdlp.exe --cuda --device 0 --output-directory benchmarks/cluster-4090 -v
```

This first lists the device and runs its hardware arithmetic self-tests. The historical solve then uses CUDA; the transport fault tests retain CPU diagnostic mode. `--output-directory` refuses an existing directory and preserves logs, state and proofs for inspection. Those artifacts include private **test** TLS keys; share the logs/proof rather than the entire directory. This one-device test does not establish multi-device or multi-machine performance.

## Storage and acknowledgement rules

The coordinator uses a shared hash table indexed by both point coordinates. A useful match can come from different worker identities. Candidate scalars undergo the original-group `dG = Q` check; proof construction verifies the signed beacon, derived target and handle-bound signature again. Replaying a journal can recover the same solution. An existing proof is verified and preserved byte for byte. The reported proof time conservatively includes all wall time since job creation, including downtime; operation counts are worker-reported telemetry.

Endpoints use the production kernel's 48-byte representation: twelve little-endian 32-bit words for `(x, y, a, b)`. Coordinates are reduced Montgomery residues with radix `2^96`; coefficients are ordinary integers modulo the subgroup order. The coordinator checks ranges, the curve equation and the distinguished-point mask using allocation-free fixed-width arithmetic. It does not perform a scalar multiplication to establish every endpoint's coefficient relation. Use certificates only for **trusted workers**: authentication establishes who sent a batch, while independent hardware self-tests and final scalar/proof verification establish correctness. This format does not establish every endpoint coefficient relation from an untrusted worker.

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

The fixed-width endpoint validator is compared against independent BigUint arithmetic over all seven current GPU curves, including malformed coordinates and coefficients. Real NVIDIA hardware measurements and multi-machine failure/throughput tests are still required.
