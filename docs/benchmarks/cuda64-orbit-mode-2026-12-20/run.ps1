[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = 'C:\Users\jgaje\ecdlp-live-runtime'
$binary = Join-Path $root 'v0.7.65-staged\cuda\ecdlp-participant-v0.7.65-x86_64-pc-windows-msvc-cuda\ecdlp.exe'
$beacon = Join-Path $root 'daily\state\jgajek\2026-12-17\beacon.json'
$runDir = Join-Path $root 'experiments\cuda64-orbit-mode-2026-12-20-r2'
$nvrtcBin = Join-Path $root 'nvrtc-12.9.86\nvidia\cuda_nvrtc\bin'
$expectedBinary = '91AC5EC94950E59D4B501281DF9F9737584A6DD72566C322DA393A05514A1CD8'
$expectedBeacon = '26038B741FC9E289AE2A406B99DC08282F7EA1D98AB284B02B4A83726289C080'
if ((Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash -ne $expectedBinary) { throw 'Release binary hash mismatch' }
if ((Get-FileHash -LiteralPath $beacon -Algorithm SHA256).Hash -ne $expectedBeacon) { throw 'Signed beacon hash mismatch' }
if (-not (Test-Path -LiteralPath (Join-Path $nvrtcBin 'nvrtc64_120_0.dll'))) { throw 'NVRTC is missing' }
$env:PATH = "$nvrtcBin;$env:PATH"
if (Test-Path -LiteralPath $runDir) { throw "Output directory already exists: $runDir" }
New-Item -ItemType Directory -Path $runDir | Out-Null
$report = [ordered]@{
    schema = 'ecdlp-participant/cuda64-orbit-mode-signed-solve/v1'
    binary_sha256 = $expectedBinary.ToLowerInvariant()
    beacon_sha256 = $expectedBeacon.ToLowerInvariant()
    curve = 'ecdlp-64'; date = '2026-12-17'; round = 34887412
    handle = 'jgajek'; gpu_threads = 131072; dp_bits = 16; nonce = 2026121701
    conditions = 'Two fresh original signed-target solves on RTX 4090; fixed nonce, same geometry and DP spacing; BN-96 co-resident; no submission. Independent audit required before publication.'
    complete = $false; runs = @()
}
function Save-Report {
    $pending = Join-Path $runDir 'results.pending.json'
    [IO.File]::WriteAllText($pending, ($report | ConvertTo-Json -Depth 8), [Text.UTF8Encoding]::new($false))
    Move-Item -Force -LiteralPath $pending -Destination (Join-Path $runDir 'results.json')
}
Save-Report
foreach ($mode in @('full', 'negation')) {
    $case = Join-Path $runDir $mode
    New-Item -ItemType Directory -Path $case | Out-Null
    $args = @('solve', '--curve', 'ecdlp-64', '--backend', 'cuda', '--handle', 'jgajek', '--date', '2026-12-17', '--beacon', $beacon, '--gpu-threads', '131072', '--dp-bits', '16', '--max-points', '4000000', '--max-seconds', '180', '--cuda-walk-nonce', '2026121701', '--out', 'proof.json')
    if ($mode -eq 'negation') { $args += '--cuda-negation-orbit' }
    $entry = [ordered]@{mode=$mode; status='incomplete'}
    $report.runs += $entry
    Save-Report
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $process = Start-Process -FilePath $binary -ArgumentList $args -WorkingDirectory $case -WindowStyle Hidden -RedirectStandardOutput (Join-Path $case 'solve.stdout.log') -RedirectStandardError (Join-Path $case 'solve.stderr.log') -PassThru -Wait
    $timer.Stop()
    $entry.exit_code = $process.ExitCode
    $entry.wall_seconds = $timer.Elapsed.TotalSeconds
    $proofPath = Join-Path $case 'proof.json'
    if ($process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $proofPath)) {
        $entry.status = 'incomplete'
        Save-Report
        throw "The $mode signed solve did not complete"
    }
    $proof = Get-Content -LiteralPath $proofPath -Raw | ConvertFrom-Json
    $signed = Get-Content -LiteralPath $beacon -Raw | ConvertFrom-Json
    if ($proof.curve_id -cne 'ecdlp-64' -or $proof.handle -cne 'jgajek' -or $proof.beacon.round -ne $signed.round -or $proof.beacon.randomness -cne $signed.randomness -or $proof.beacon.signature -cne $signed.signature) { throw 'Proof identity mismatch' }
    $verified = Start-Process -FilePath $binary -ArgumentList @('verify', $proofPath) -WorkingDirectory $case -WindowStyle Hidden -RedirectStandardOutput (Join-Path $case 'verify.stdout.log') -RedirectStandardError (Join-Path $case 'verify.stderr.log') -PassThru -Wait
    if ($verified.ExitCode -ne 0) { throw "The $mode proof failed native verification" }
    $entry.status = 'verified-native'
    $entry.proof = "$mode/proof.json"
    $entry.compute_ms = [int64]$proof.compute_ms
    $entry.total_ops = [int64]$proof.total_ops
    $entry.ops_per_compute_second = [math]::Round($entry.total_ops * 1000.0 / $entry.compute_ms, 3)
    $entry.proof_sha256 = (Get-FileHash -LiteralPath $proofPath -Algorithm SHA256).Hash.ToLowerInvariant()
    $entry.stderr_sha256 = (Get-FileHash -LiteralPath (Join-Path $case 'solve.stderr.log') -Algorithm SHA256).Hash.ToLowerInvariant()
    Save-Report
}
$report.complete = $true
Save-Report
