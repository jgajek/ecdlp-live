# Shared GPU jobs

A cluster lets several GPUs work on the same puzzle. **Workers** do the calculations. A **coordinator** remembers selected points from every worker, checks when paths meet, and saves the final verified proof. Workers make outbound connections, so they need to reach only the coordinator.

v0.5.1 introduced native TLS authentication, multiple device streams per worker process, durable batch replay and persistent per-job GPU contexts. The network workflow is tested with the production GPU arithmetic running on CPUs; real NVIDIA execution, multi-machine measurements and large-cluster capacity remain to be verified. The v0.7.10 downloads support seven curves; v0.7.17 adds BN-96 as an eighth, and v0.7.18 adds SS-68 as a ninth. v0.7.1 prepares CUDA sessions before assignment polling and reuses them between assignments. Automatic daily assignment scheduling, journal compaction and distributed sieve computation remain development work.

## Quick setup: download, join, and keep checking in

Use the same release, v0.5.1 or newer, on every machine. The coordinator needs the ordinary CPU executable. Workers need the CUDA executable, compatible NVIDIA drivers and CUDA Toolkit 12.x; run `cuda-check --device 0` on each GPU machine first. Normal cluster operations require no Python, OpenSSL command line or external certificate service.

On the coordinator, use an IP address or DNS name that workers can reach. Do not include a protocol, port or brackets in `--host`; supply IPv6 addresses bare.

```powershell
./ecdlp.exe cluster init --handle YOUR_HANDLE --host 192.168.1.10
./ecdlp.exe cluster start
```

Setup verifies the signed daily beacon and creates today's UTC `ecdlp-80` job. It generates a strong random password in `cluster/join-password.txt`. Read that file and share the password privately with your workers. To choose your own password, supply `--password-file PATH` during setup. Passwords must be 8–128 UTF-8 bytes, without embedded newlines or NUL. Do not use a password from another service.

Workers download and extract the CUDA client, open a terminal in that folder and run:

```powershell
./ecdlp.exe cluster join --connect 192.168.1.10:7639
```

Enter the password at the hidden prompt. The worker authenticates the coordinator, creates a local private key, receives a client certificate and saves `worker/cluster.json`. It immediately starts checking in for assignments. The password is never sent directly over the network or saved on the worker. For automation, use `--password-file PATH`; keep that input file private and remove it yourself when no longer needed. `--no-start` enrolls without starting computation.

Use `--devices 0,1` to select multiple GPUs when joining. Use `cluster start --devices 0,1` for a temporary override later. `--seconds 3600` bounds the worker agent's runtime; without it, an enrolled agent keeps checking in until stopped with Ctrl+C. It waits after a solve or while assignments are paused, then takes the next available assignment. Check-ins normally occur every two seconds. v0.7.1 reuses a prepared GPU context across assignments as described below.

Workers initiate outbound connections to TCP **7639** for enrollment and **7638** for authenticated work and check-ins. Allow both through the coordinator's firewall on the intended network. Setup does not change firewall rules, provision machines or install background services. `--port 9000` changes the work port and defaults enrollment to 9001; `--join-port N` chooses enrollment separately. Setup listens on all IPv4 interfaces unless you use `--listen-ip 127.0.0.1` for local practice or `--listen-ip ::` for IPv6.

After a stop, run `cluster start` from the original terminal folder or the generated worker folder. Both `start` and `check` discover `cluster.json`, `cluster/cluster.json` or `worker/cluster.json`. If several exist, they require `--config PATH` rather than guessing. All relative paths inside a profile resolve from that profile's own directory. Keep each worker's identity and `worker-state/` together; do not clone an active worker's state onto another machine.

## Assign new work without rejoining

On the coordinator, choose today's puzzle with one command:

```powershell
./ecdlp.exe cluster assign --curve ecdlp-64
```

This verifies the beacon, prepares a new job using the original setup handle and resource limits, and publishes its identity atomically. Enrolled workers detect the assignment, stop the previous search, replay saved pending work and start the new job. They retain independent state for each job. Nothing is submitted automatically.

To pause computation, run `cluster assign --pause`. To resume an existing job, run `cluster assign --job PATH_TO_JOB_DIRECTORY`. Preparing a fresh assignment of the same puzzle starts a separate job; use `--job` to preserve and continue the original search. A historical assignment accepts `--date`, `--beacon` and optional `--dp-bits` alongside `--curve`. Merely crossing UTC midnight does not change the active assignment: this command does not install a daily schedule.

Run `cluster check` for current assignment progress. While the coordinator is stopped, use `cluster check --offline` to inspect the active job's journal; it holds exclusive locks and refuses concurrent coordinator access. A paused catalog reports that it is paused. Use lower-level `cluster status --directory PATH` to inspect a particular retained job while stopped.

| Location | Contents |
| --- | --- |
| `cluster/cluster.json` | Coordinator launch and status settings. |
| `cluster/catalog.json` | Active assignment and retained job directories. |
| `cluster/join-password.txt` | Password for new worker enrollment; keep private. |
| `cluster/job/` | Initial puzzle manifest, journal and eventual `proof.json`. |
| `cluster/jobs/JOB_ID/` | Subsequent prepared jobs and their journals/proofs. |
| `cluster/tls/` | Private authority and server identity; keep on the coordinator. |
| `worker/` on each joined machine | Only its own identity, profile and saved work; no join password. |

The coordinator retains up to **32 jobs**, including the initial job. It keeps old jobs available for exact pending-batch replay after reassignment and restart. Each retained job has its own configured point/journal limits and can consume RAM and disk; this is not a total cluster memory budget. Create a new cluster directory once the catalog is full and preserve the old directory for recovery. Do not remove catalog entries while serving.

## Enrollment and recovery details

Enrollment uses the pinned native [SPAKE2 implementation](https://docs.rs/spake2/0.4.0/spake2/) with role-separated HMAC-SHA256 key confirmation and authenticated credential delivery. The enrollment endpoint carries PAKE messages and public certificate material, not worker private keys. Subsequent check-ins and uploads require private-CA TLS 1.3 client certificates. PAKE runs are ephemeral, validate canonical nonzero prime-order exchange points and bind to the worker's public key; changing enrollment messages or credentials invalidates confirmation. Enrollment is limited to one accepted attempt per second globally, and shares the coordinator's connection bound. Busy or temporarily unreachable coordinators are retried automatically for up to one minute, using a fresh PAKE exchange each time. A wrong password fails immediately. No local folder is published on authentication failure. A disk failure after authentication can leave partial files: preserve them and choose a fresh `--directory` for another attempt.

Changing `cluster/join-password.txt` changes the password for future joins without replacing existing worker identities. It does **not** revoke enrolled workers. Keep enrollment access and the CA private; restrict the enrollment port after distributing identities if appropriate. Existing named certificate folders and older single-job profiles remain supported.

Repeat `start` to recover from a stop or crash; do not rerun `init`. Workers reconnect after temporary transport errors and keep their exact pending batch until its durable acknowledgement. Before accepting a new assignment, an agent retries saved pending batches from its previous jobs. `cluster start --replay-only` performs that recovery without initializing GPUs, including saved streams from devices that are no longer selected or installed. Authentication, assignment and acknowledgement mismatches fail closed. A storage-budget rejection preserves the batch: stop the coordinator, raise the affected manifest's documented limits, restart, and replay. Active walks and queued endpoints not yet saved can be lost in an abrupt crash.

Setup writes the coordinator profile last and refuses an existing output directory. Beacon and puzzle errors occur before creating output. `assign --curve` prepares a job before publishing it; if publishing fails, its prepared directory is retained and can be assigned explicitly with `--job`. Keep catalog paths, TLS identity and journals together across restarts. Generated job paths are relative to the catalog so the coordinator folder can be relocated while stopped; explicitly assigned external directories retain their own locations.

### Optional manual worker folders

For deployments that distribute credentials themselves, `cluster init --workers workstation1,workstation2` also generates `cluster/workers/NAME/` folders with pinned single-job profiles and `START-HERE.txt`. Copy each worker only its own folder, place the CUDA executable there, then run `cluster start`. These profiles stay on the original job and do not poll for new assignments. Use password enrollment for automatic work discovery. The coordinator keeps its original worker folders for its status credential.

## Practice locally without GPUs or live submissions

From an extracted release or the repository, create a small historical job using the included signed beacon:

```powershell
./ecdlp.exe cluster init --directory cluster-practice --host localhost --listen-ip 127.0.0.1 --handle YOUR_HANDLE --curve ecdlp-36 --workers practice1,practice2 --date 2026-12-06 --beacon fixtures/beacon-2026-12-06.json
./ecdlp.exe cluster start --config cluster-practice/cluster.json
```

In two other terminals, enroll these workers. `cpu-check` runs the production GPU arithmetic on the CPU for diagnostic purposes; it is not a competitive CPU solver. These password-file examples keep the entire practice run on your own computer.

```powershell
./ecdlp.exe cluster join --connect localhost:7639 --password-file cluster-practice/join-password.txt --directory practice-worker1 --backend cpu-check --seconds 30
./ecdlp.exe cluster join --connect localhost:7639 --password-file cluster-practice/join-password.txt --directory practice-worker2 --backend cpu-check --seconds 30
```

Check with `cluster check --config cluster-practice/cluster.json`. When solved, verify `cluster-practice/job/proof.json`. Nothing in this workflow submits a proof. To inspect the journal while the coordinator is stopped, use `cluster check --offline --config cluster-practice/cluster.json`.

## Everyday operations and recovery

| Task | Command |
| --- | --- |
| Start or resume from a generated folder or its default parent | `ecdlp cluster start` |
| Read live progress in another terminal | `ecdlp cluster check` |
| Inspect a stopped coordinator and recover an incomplete journal tail | `ecdlp cluster check --offline` |
| Retry only a worker's saved pending batch | `ecdlp cluster start --replay-only` |
| Use another saved job | Add `--config PATH/cluster.json` |

On Windows PowerShell, use `./ecdlp.exe` for the executable. `--offline` requires a coordinator profile and the exclusive job lock: it refuses to inspect a running coordinator. It replays the journal, checks checksums and may truncate an incomplete final append; a complete damaged frame is rejected. It does not contact workers or submit anything. Normal `check` always contacts the authenticated coordinator and never silently substitutes old local status after a connection failure.

If workers cannot connect, first confirm that the coordinator is running, its saved host is reachable, and the configured TCP port is allowed through its firewall. Keep using the same profiles and credentials after a network outage. If a worker has a saved pending batch, replay it with the command above; the coordinator acknowledges duplicates without counting them twice. For a storage-limit rejection, stop the coordinator, raise the documented manifest limits, then restart and replay. Do not delete state or rerun setup to address a temporary failure.

## Advanced: separate job and TLS setup

The following lower-level commands remain available for existing deployments and custom directory layouts. New setups can use the saved-profile workflow above.

### Prepare a job

```powershell
./ecdlp.exe cluster prepare --curve ecdlp-80 --handle YOUR_HANDLE --dp-bits 22 --directory cluster-job
./ecdlp.exe cluster status --directory cluster-job
```

Preparation verifies the signed daily beacon, derives the original target, constructs the exact CUDA transition table, and saves `job.json`. It refuses to overwrite an existing job. The coordinator can be built without CUDA or NVIDIA hardware. Jobs support ECDLP-36/52/64/80/96 and SS-36/52. Source builds after v0.7.10 also support BN-96: update both the coordinator and workers to use that new curve. Existing seven-curve job identities and wire records retain their format. Larger GPU engines remain development work. No command in this module submits a proof.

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

### Development: resident GPU sessions

A worker process retains up to 16 CUDA device sessions and one compiled PTX program. Moving to another assignment reuses the device context, module and kernel handles. Target parameters, transition tables, walk state and output buffers are allocated separately for each assignment, and every target still passes the hardware arithmetic and batch checks. Device initialization can run concurrently on different devices; simultaneous requests for one device share one constructor. Failed construction remains retryable. If all cache slots are occupied, additional device callers use an uncached session.

After replaying saved pending work, a CUDA agent prepares all selected devices concurrently before polling for assignments. A private test job loads and launches the production kernels, and its output is checked against CPU replay. These warmup records never enter an assignment's upload or operation counts. Every real assignment still creates fresh buffers and runs its target-specific checks. `--replay-only` returns before any GPU initialization.

Idle agents retain some GPU memory for these sessions until the process exits. Restarting an agent rebuilds them and follows the existing pending-batch recovery procedure. GPU execution errors still stop the affected worker process. Setup can extend a short agent runtime limit; the agent checks its stop/deadline again before assignment polling. Reuse across the separate child processes of the standalone daily runner remains unfinished.

`cuda-check` now drops the caller's original session handle, reopens the session on another host thread, and interleaves two curve jobs with separate buffers. It compares their complete distinguished-point outputs against independent CPU replay. The packaged `test-cuda.ps1` invokes this diagnostic automatically. Real RTX 4090 execution and complete GPU solve timings remain required before claiming a startup or solve-time improvement.

Tests cover a constructed collision contributed by two workers, ACK loss/retry, replay/restart, wrong job identities, invalid endpoints, conflicting/skipped sequences, resource limits, damaged checksums, interrupted appends and write failure. The CUDA-feature suite also executes two independent instances of the actual C++/CUDA walk kernel on the CPU against a signed historical daily target, requires a cross-worker collision, saves a verified proof, then replays and preserves that proof. This tests shared mathematical work and storage, not NVIDIA execution or network throughput.

The fixed-width endpoint validator is compared against independent BigUint arithmetic over all eight source-build GPU curves, including malformed coordinates and coefficients. BN-96 also exercises full-width scalar collision recovery, replayed acknowledgements and journal restart. Real multi-machine failure/throughput measurements are still required.
