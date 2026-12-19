$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$runtime = 'C:\Users\jgaje\ecdlp-live-runtime'
$exe = Join-Path $runtime 'v0.7.60-staged\cuda\ecdlp-participant-v0.7.60-x86_64-pc-windows-msvc-cuda\ecdlp.exe'
$beacon = Join-Path $runtime 'daily\state\jgajek\2026-12-18\beacon.json'
$nvrtc = Join-Path $runtime 'nvrtc-12.9.86\nvidia\cuda_nvrtc\bin'
$out = Join-Path $runtime 'experiments\cuda-negation-v0760-2026-12-19'
if ((Get-FileHash -Algorithm SHA256 -LiteralPath $exe).Hash.ToLowerInvariant() -ne
    '4bc0b8148a8a771691293df3e016c5839e648a067d4e4f50b46f7b1c48ea7649') {
    throw 'Official CUDA executable hash changed'
}
if ((Get-FileHash -Algorithm SHA256 -LiteralPath $beacon).Hash.ToLowerInvariant() -ne
    '67d51fee5692df331b82548b090495f3a1244be54789171f9ed511bdf196160d') {
    throw 'Signed December 18 beacon hash changed'
}
if (Test-Path -LiteralPath $out) { throw 'Output directory already exists' }
if (-not (Test-Path -LiteralPath (Join-Path $nvrtc 'nvrtc64_120_0.dll'))) {
    throw 'NVRTC is missing'
}
$env:PATH = "$nvrtc;$env:PATH"
$null = New-Item -ItemType Directory -Path $out
$beaconData = Get-Content -Raw -LiteralPath $beacon | ConvertFrom-Json
$report = [ordered]@{
    schema = 'ecdlp-participant/cuda-negation-matched-signed-solves/v1'
    curve = 'ecdlp-64'
    date = '2026-12-18'
    round = $beaconData.round
    handle = 'jgajek'
    binary_sha256 = '4bc0b8148a8a771691293df3e016c5839e648a067d4e4f50b46f7b1c48ea7649'
    beacon_sha256 = '67d51fee5692df331b82548b090495f3a1244be54789171f9ed511bdf196160d'
    gpu_threads = 32768
    dp_bits = 20
    runs = @()
    complete = $false
}
function Save-Report {
    $pending = Join-Path $out 'results.pending.json'
    $report | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 -LiteralPath $pending
    Move-Item -Force -LiteralPath $pending -Destination (Join-Path $out 'results.json')
}
Save-Report
$plan = @(
    @{tag='baseline-1'; nonce='2026121801'; orbit=$false},
    @{tag='orbit-1'; nonce='2026121801'; orbit=$true},
    @{tag='orbit-2'; nonce='2026121802'; orbit=$true},
    @{tag='baseline-2'; nonce='2026121802'; orbit=$false}
)
foreach ($spec in $plan) {
    $case = Join-Path $out $spec.tag
    $null = New-Item -ItemType Directory -Path $case
    $peers = @(Get-CimInstance Win32_Process -Filter "Name = 'ecdlp.exe'" |
        Where-Object { $_.CommandLine -match 'solve --curve ecdlp-96' } |
        Select-Object -ExpandProperty ProcessId)
    if ($peers.Count -ne 1) { throw 'Expected one ongoing ECDLP-96 CUDA solve' }
    $proofPath = Join-Path $case 'proof.json'
    $args = @('solve','--curve','ecdlp-64','--backend','cuda','--gpu-kernel','l2',
        '--threads','1','--handle','jgajek','--date','2026-12-18','--beacon',$beacon,
        '--device','0','--gpu-threads','32768','--dp-bits','20',
        '--cuda-walk-nonce',$spec.nonce,'--max-points','1000000',
        '--max-seconds','300','--out',$proofPath)
    if ($spec.orbit) { $args += '--cuda-negation-orbit' }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $process = Start-Process -FilePath $exe -ArgumentList $args -WorkingDirectory $case `
        -Wait -PassThru -WindowStyle Hidden `
        -RedirectStandardOutput (Join-Path $case 'solve.stdout.log') `
        -RedirectStandardError (Join-Path $case 'solve.stderr.log')
    $timer.Stop()
    if ($process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $proofPath)) {
        throw "Signed solve did not complete: $($spec.tag), exit $($process.ExitCode)"
    }
    $proof = Get-Content -Raw -LiteralPath $proofPath | ConvertFrom-Json
    if ($proof.curve_id -cne 'ecdlp-64' -or $proof.handle -cne 'jgajek' -or
        $proof.beacon.round -ne $beaconData.round -or
        $proof.beacon.signature -cne $beaconData.signature -or
        $proof.threads -ne 32768) {
        throw "Signed proof identity mismatch: $($spec.tag)"
    }
    if ($spec.orbit -and $proof.engine_revision -notmatch 'negation-orbit-v1') {
        throw "Orbit engine revision missing: $($spec.tag)"
    }
    if (-not $spec.orbit -and $proof.engine_revision -match 'negation-orbit') {
        throw "Unexpected orbit engine revision: $($spec.tag)"
    }
    $check = Start-Process -FilePath $exe -ArgumentList @('verify',$proofPath) `
        -Wait -PassThru -WindowStyle Hidden `
        -RedirectStandardOutput (Join-Path $case 'verify.stdout.log') `
        -RedirectStandardError (Join-Path $case 'verify.stderr.log')
    if ($check.ExitCode -ne 0) { throw "Native proof verification failed: $($spec.tag)" }
    $report.runs += [ordered]@{
        tag = $spec.tag
        nonce = $spec.nonce
        orbit = $spec.orbit
        cuda_peer_pids = $peers
        wall_seconds = $timer.Elapsed.TotalSeconds
        compute_ms = $proof.compute_ms
        total_ops = $proof.total_ops
        proof_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $proofPath).Hash.ToLowerInvariant()
        proof = "$($spec.tag)/proof.json"
    }
    Save-Report
    Write-Output "COMPLETE=$($spec.tag) COMPUTE_MS=$($proof.compute_ms) OPS=$($proof.total_ops)"
}
$report.complete = $true
Save-Report
