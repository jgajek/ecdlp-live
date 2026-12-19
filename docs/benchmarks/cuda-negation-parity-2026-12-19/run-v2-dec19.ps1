$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$runtime = 'C:\Users\jgaje\ecdlp-live-runtime'
$released = Join-Path $runtime 'v0.7.60-staged\cuda\ecdlp-participant-v0.7.60-x86_64-pc-windows-msvc-cuda\ecdlp.exe'
$candidate = Join-Path $runtime 'v0.7.60-staged\cuda-negation-parity-v2.exe'
$beacon = Join-Path $runtime 'daily\state\jgajek\2026-12-19\beacon.json'
$nvrtc = Join-Path $runtime 'nvrtc-12.9.86\nvidia\cuda_nvrtc\bin'
$out = Join-Path $runtime 'experiments\cuda-negation-parity-v2-2026-12-19-target19'
$releasedHash = '4bc0b8148a8a771691293df3e016c5839e648a067d4e4f50b46f7b1c48ea7649'
$candidateHash = '07781b11e221863a64b4a6dbf3d8f5b08030b518c9470717d8fc7c0a5158de35'
$beaconHash = 'f00042e318cbecaab83bd48c6029c10b7aeb419164317c3edd03bab80115d512'
if ((Get-FileHash -Algorithm SHA256 -LiteralPath $released).Hash.ToLowerInvariant() -ne $releasedHash -or
    (Get-FileHash -Algorithm SHA256 -LiteralPath $candidate).Hash.ToLowerInvariant() -ne $candidateHash -or
    (Get-FileHash -Algorithm SHA256 -LiteralPath $beacon).Hash.ToLowerInvariant() -ne $beaconHash) {
    throw 'An input hash changed'
}
if (Test-Path -LiteralPath $out) { throw 'Output directory already exists' }
if (-not (Test-Path -LiteralPath (Join-Path $nvrtc 'nvrtc64_120_0.dll'))) {
    throw 'NVRTC is missing'
}
$env:PATH = "$nvrtc;$env:PATH"
$null = New-Item -ItemType Directory -Path $out
$beaconData = Get-Content -Raw -LiteralPath $beacon | ConvertFrom-Json
$report = [ordered]@{
    schema = 'ecdlp-participant/cuda-negation-parity-matched-signed-solves/v1'
    curve = 'ecdlp-64'
    date = '2026-12-19'
    round = $beaconData.round
    handle = 'jgajek'
    released_sha256 = $releasedHash
    candidate_sha256 = $candidateHash
    beacon_sha256 = $beaconHash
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
    @{tag='released-1'; nonce='2026121901'; binary=$released; revision='negation-orbit-v1'},
    @{tag='parity-1'; nonce='2026121901'; binary=$candidate; revision='negation-orbit-v2'},
    @{tag='parity-2'; nonce='2026121902'; binary=$candidate; revision='negation-orbit-v2'},
    @{tag='released-2'; nonce='2026121902'; binary=$released; revision='negation-orbit-v1'}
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
        '--threads','1','--handle','jgajek','--date','2026-12-19','--beacon',$beacon,
        '--device','0','--gpu-threads','32768','--dp-bits','20',
        '--cuda-walk-nonce',$spec.nonce,'--max-points','1000000',
        '--max-seconds','300','--out',$proofPath,'--cuda-negation-orbit')
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $process = Start-Process -FilePath $spec.binary -ArgumentList $args -WorkingDirectory $case `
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
        $proof.threads -ne 32768 -or
        $proof.engine_revision -notmatch $spec.revision) {
        throw "Signed proof identity mismatch: $($spec.tag)"
    }
    $check = Start-Process -FilePath $released -ArgumentList @('verify',$proofPath) `
        -Wait -PassThru -WindowStyle Hidden `
        -RedirectStandardOutput (Join-Path $case 'verify.stdout.log') `
        -RedirectStandardError (Join-Path $case 'verify.stderr.log')
    if ($check.ExitCode -ne 0) { throw "Native proof verification failed: $($spec.tag)" }
    $report.runs += [ordered]@{
        tag = $spec.tag
        nonce = $spec.nonce
        revision = $spec.revision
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
