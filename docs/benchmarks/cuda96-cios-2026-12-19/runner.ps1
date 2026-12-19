$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Root = 'C:\Users\jgaje\ecdlp-live-runtime'
$Candidate = Join-Path $Root 'candidates\cuda96-cios-2026-12-18'
$Baseline = Join-Path $Candidate 'baseline-v0.7.53.exe'
$New = Join-Path $Candidate 'ecdlp.exe'
$Beacon = Join-Path $Root 'daily\state\jgajek\2026-12-18\beacon.json'
$Nvrtc = Join-Path $Root 'nvrtc-12.9.86\nvidia\cuda_nvrtc\bin'
$Output = Join-Path $Candidate 'matched64-2026-12-18'
if ((Get-FileHash -Algorithm SHA256 -LiteralPath $Baseline).Hash -cne '7F5B04B88072A7F2909CAD17EBF23D95C6C408FD08342D261728E42004C919C0') { throw 'Published baseline hash changed' }
if ((Get-FileHash -Algorithm SHA256 -LiteralPath $New).Hash -cne 'AFA571B499225CE2131E97CB5501D61C4E455D5E526FAA7873A94CFB0DCD9000') { throw 'Draft candidate hash changed' }
if ((Get-FileHash -Algorithm SHA256 -LiteralPath $Beacon).Hash -cne '67D51FEE5692DF331B82548B090495F3A1244BE54789171F9ED511BDF196160D') { throw 'Original signed beacon changed' }
if (-not (Test-Path -LiteralPath (Join-Path $Nvrtc 'nvrtc64_120_0.dll'))) { throw 'NVRTC missing' }
if (Test-Path -LiteralPath $Output) { throw 'Matched output directory already exists' }
$env:PATH = "$Nvrtc;$env:PATH"
$BeaconData = Get-Content -Raw -LiteralPath $Beacon | ConvertFrom-Json
$null = New-Item -ItemType Directory -Path $Output
$Report = [ordered]@{
    schema = 'ecdlp-participant/cuda-matched-signed-solves/v1'
    curve = 'ecdlp-64'; date = '2026-12-18'; handle = 'jgajek'; round = $BeaconData.round
    beacon_sha256 = '67d51fee5692df331b82548b090495f3a1244be54789171f9ed511bdf196160d'
    baseline_sha256 = '7f5b04b88072a7f2909cad17ebf23d95c6c408fd08342d261728e42004c919c0'
    candidate_sha256 = 'afa571b499225ce2131e97cb5501d61c4e455d5e526faa7873a94cfb0dcd9000'
    conditions = 'Four fresh full signed target solves in ABBA order with two fixed nonces; prior BN-96 CUDA search may share the GPU. No submissions. Native proof checks included; independent audit pending.'
    runs = @(); complete = $false
}
function Save-Report {
    $pending = Join-Path $Output 'results.pending.json'
    $Report | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 -LiteralPath $pending
    Move-Item -Force -LiteralPath $pending -Destination (Join-Path $Output 'results.json')
}
Save-Report
$Plan = @(
    @{tag='baseline-1'; binary=$Baseline; nonce='2026121801'},
    @{tag='candidate-1'; binary=$New; nonce='2026121801'},
    @{tag='candidate-2'; binary=$New; nonce='2026121802'},
    @{tag='baseline-2'; binary=$Baseline; nonce='2026121802'}
)
foreach ($Spec in $Plan) {
    $Case = Join-Path $Output $Spec.tag
    $null = New-Item -ItemType Directory -Path $Case
    $GpuPeers = @(Get-CimInstance Win32_Process -Filter "name = 'ecdlp.exe'" |
        Where-Object { $_.CommandLine -match '--backend cuda' } |
        Select-Object -ExpandProperty ProcessId)
    $Args = @('solve','--curve','ecdlp-64','--backend','cuda','--threads','1',
        '--handle','jgajek','--date','2026-12-18','--beacon',$Beacon,
        '--device','0','--gpu-threads','32768','--dp-bits','20',
        '--cuda-walk-nonce',$Spec.nonce,'--max-points','1000000',
        '--max-seconds','180','--out','proof.json')
    Push-Location -LiteralPath $Case
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $old = $ErrorActionPreference
    try {
        $ErrorActionPreference = 'Continue'
        $global:LASTEXITCODE = -1
        & $Spec.binary @Args 1> 'solve.stdout.log' 2> 'solve.stderr.log'
        $solveExit = $LASTEXITCODE
    } finally { $ErrorActionPreference = $old; $timer.Stop(); Pop-Location }
    if ($solveExit -ne 0 -or -not (Test-Path -LiteralPath (Join-Path $Case 'proof.json'))) {
        throw "Signed solve did not complete: $($Spec.tag), exit $solveExit"
    }
    $ProofPath = Join-Path $Case 'proof.json'
    $Proof = Get-Content -Raw -LiteralPath $ProofPath | ConvertFrom-Json
    if ($Proof.curve_id -cne 'ecdlp-64' -or $Proof.handle -cne 'jgajek' -or
        $Proof.beacon.round -ne $BeaconData.round -or $Proof.beacon.signature -cne $BeaconData.signature -or
        $Proof.threads -ne 32768 -or $Proof.engine_revision -notmatch '\+cuda-mont96-v2(?:$|\+)') {
        throw "Signed proof identity mismatch: $($Spec.tag)"
    }
    $old = $ErrorActionPreference
    try {
        $ErrorActionPreference = 'Continue'
        $global:LASTEXITCODE = -1
        & $Spec.binary verify $ProofPath 1> (Join-Path $Case 'verify.stdout.log') 2> (Join-Path $Case 'verify.stderr.log')
        $verifyExit = $LASTEXITCODE
    } finally { $ErrorActionPreference = $old }
    if ($verifyExit -ne 0) { throw "Native proof verification failed: $($Spec.tag)" }
    $Report.runs += [ordered]@{
        tag = $Spec.tag; nonce = $Spec.nonce; status = 'verified-native'
        concurrent_cuda_pids_at_start = $GpuPeers
        wall_seconds = $timer.Elapsed.TotalSeconds; compute_ms = $Proof.compute_ms
        ops = $Proof.ops; proof_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $ProofPath).Hash.ToLowerInvariant()
        proof = "$($Spec.tag)/proof.json"
    }
    Save-Report
}
$Report.complete = $true
Save-Report
