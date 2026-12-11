# Hardware diagnostics followed by actual signed daily solves. Never submits.
[CmdletBinding()]
param(
    [string]$Binary = '',
    [int]$Device = 0,
    [int]$Seconds = 30,
    [int]$GpuThreads = 32768,
    [int]$MaxPoints = 1000000,
    [int]$DpBits = 0,
    [string]$OutputDirectory = 'benchmarks/cuda-workstation',
    [ValidateSet('ecdlp-36','ecdlp-52','ecdlp-64','ecdlp-80','ecdlp-96','ss-36','ss-52','bn-96')]
    [string[]]$Curves = @('ecdlp-36','ecdlp-52','ecdlp-64','ss-36','ss-52'),
    [string]$Date = '2026-12-08',
    [string]$Beacon = '',
    [ValidatePattern('^[A-Za-z0-9_]{1,15}$')][string]$Handle = 'CUDA_CHECK'
)
$ErrorActionPreference = 'Stop'
if (-not $Binary) { $Binary = Join-Path $PSScriptRoot '../ecdlp.exe' }
if (-not $Beacon) { $Beacon = Join-Path $PSScriptRoot '../fixtures/beacon-2026-12-08.json' }
function Get-Sha256 {
    param([string]$LiteralPath)
    $Hasher = [Security.Cryptography.SHA256]::Create()
    $Stream = [IO.File]::OpenRead($LiteralPath)
    try { return [BitConverter]::ToString($Hasher.ComputeHash($Stream)).Replace('-', '').ToLowerInvariant() }
    finally { $Stream.Dispose(); $Hasher.Dispose() }
}
$Curves = @($Curves | ForEach-Object { $_.ToLowerInvariant() })
function Invoke-CapturedNative {
    param([string[]]$Arguments, [string]$Stdout, [string]$Stderr)
    # Windows PowerShell can turn native stderr progress into ErrorRecords.
    # Decide success from the native exit code, while retaining both log streams.
    $PreviousPreference = $ErrorActionPreference
    $global:LASTEXITCODE = -1
    try {
        $ErrorActionPreference = 'Continue'
        & $Binary @Arguments 1> $Stdout 2> $Stderr
        return $LASTEXITCODE
    } finally { $ErrorActionPreference = $PreviousPreference }
}
if ($Seconds -lt 1 -or $Seconds -gt 86400 -or $Device -lt 0 -or $GpuThreads -lt 128 -or $GpuThreads -gt 131072 -or $MaxPoints -lt 1 -or $MaxPoints -gt 4000000 -or ($DpBits -ne 0 -and ($DpBits -lt 1 -or $DpBits -gt 30))) {
    throw 'Seconds must be 1-86400, Device nonnegative, GpuThreads 128-131072, MaxPoints 1-4000000, and DpBits 0 or 1-30.'
}
if ($Curves.Count -eq 0 -or @($Curves | Select-Object -Unique).Count -ne $Curves.Count) {
    throw 'Choose distinct curves.'
}
$null = [datetime]::ParseExact($Date, 'yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture)
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$Beacon = (Resolve-Path -LiteralPath $Beacon).Path
$BeaconData = Get-Content -Raw -LiteralPath $Beacon | ConvertFrom-Json
if (Test-Path -LiteralPath $OutputDirectory) { throw "Choose a new OutputDirectory: $OutputDirectory already exists" }
$null = New-Item -ItemType Directory -Path $OutputDirectory
$OutputDirectory = (Resolve-Path -LiteralPath $OutputDirectory).Path
$Version = & $Binary --version
if ($LASTEXITCODE -ne 0) { throw 'Cannot read executable version' }
$Report = [ordered]@{
    schema = 'ecdlp-participant/gpu-actual-curve-solves/v1'
    utc = [datetime]::UtcNow.ToString('o')
    binary_version = [string]$Version
    binary_sha256 = Get-Sha256 -LiteralPath $Binary
    os = [Environment]::OSVersion.VersionString
    logical_cpus = [Environment]::ProcessorCount
    device = $Device; gpu_threads = $GpuThreads; max_points = $MaxPoints; dp_bits = $DpBits; seconds_per_curve = $Seconds
    date = $Date; handle = $Handle; curves = $Curves
    beacon = $BeaconData
    beacon_sha256 = Get-Sha256 -LiteralPath $Beacon
    conditions = 'Fresh client process and case directory per actual daily target, after hardware diagnostics. Driver caches, power, thermals and background activity uncontrolled. Timed launch through proof output; subsequent verification excluded. No submissions.'
    independent_verification = 'Pending: independently audit the saved proofs before publishing comparisons.'
    runs = @(); complete = $false
}
function Save-Results {
    $Destination = Join-Path $OutputDirectory 'results.json'
    $Pending = Join-Path $OutputDirectory 'results.pending.json'
    $Report | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $Pending -Encoding UTF8
    # Both absolute file paths are fixed children of the chosen output directory.
    if ([IO.File]::Exists($Destination)) { [IO.File]::Replace($Pending, $Destination, [NullString]::Value) }
    else { [IO.File]::Move($Pending, $Destination) }
}
Save-Results
$SourceRecord = Join-Path (Split-Path -Parent $Binary) 'SOURCE.txt'
if (Test-Path -LiteralPath $SourceRecord) { Copy-Item -LiteralPath $SourceRecord -Destination (Join-Path $OutputDirectory 'SOURCE.txt') }
& nvidia-smi | Set-Content -LiteralPath (Join-Path $OutputDirectory 'nvidia-smi.txt') -Encoding UTF8
if ($LASTEXITCODE -ne 0) { throw 'nvidia-smi failed' }
$SelfTestExit = Invoke-CapturedNative -Arguments @('cuda-check','--device',"$Device") -Stdout (Join-Path $OutputDirectory 'self-test.json') -Stderr (Join-Path $OutputDirectory 'self-test.log')
if ($SelfTestExit -ne 0) { throw 'CUDA hardware self-test failed; see self-test.log' }
$null = New-Item -ItemType Directory -Path (Join-Path $OutputDirectory 'cases')
foreach ($Curve in $Curves) {
    $Case = Join-Path $OutputDirectory "cases/$Curve"
    $null = New-Item -ItemType Directory -Path $Case
    $Proof = Join-Path $Case 'proof.json'
    $Entry = [ordered]@{ curve = $Curve; round = $BeaconData.round; status = 'incomplete' }
    Push-Location -LiteralPath $Case
    $Timer = [Diagnostics.Stopwatch]::StartNew()
    try {
        $SolveArguments = @('solve','--backend','cuda','--curve',$Curve,'--handle',$Handle,'--date',$Date,'--beacon',$Beacon,'--threads','1','--device',"$Device",'--gpu-threads',"$GpuThreads",'--max-points',"$MaxPoints",'--max-seconds',"$Seconds",'--checkpoint','checkpoint.json','--out','proof.json')
        if ($DpBits -gt 0) { $SolveArguments += @('--dp-bits',"$DpBits") }
        $SolveExit = Invoke-CapturedNative -Arguments $SolveArguments -Stdout 'solve.stdout.log' -Stderr 'solve.stderr.log'
    } finally { $Timer.Stop(); Pop-Location }
    try {
        if ($SolveExit -eq 0) {
            $Value = Get-Content -Raw -LiteralPath $Proof | ConvertFrom-Json
            if ($Value.curve_id -cne $Curve -or $Value.handle -cne $Handle -or $Value.threads -ne $GpuThreads -or
                $Value.beacon.round -ne $BeaconData.round -or $Value.beacon.randomness -cne $BeaconData.randomness -or
                $Value.beacon.signature -cne $BeaconData.signature -or $Value.engine_revision -notmatch '\+cuda-mont96-v2(?:$|\+)') {
                throw 'Proof identity, beacon, GPU thread count or engine does not match the exact case.'
            }
            $VerifyExit = Invoke-CapturedNative -Arguments @('verify',$Proof) -Stdout (Join-Path $Case 'verify.stdout.log') -Stderr (Join-Path $Case 'verify.stderr.log')
            if ($VerifyExit -ne 0) { throw 'Native beacon, target and signature verification failed.' }
            $Entry.status = 'verified-native'
            $Entry.solve_wall_seconds = $Timer.Elapsed.TotalSeconds
            $Entry.reported_compute_ms = $Value.compute_ms
            $Entry.proof = "cases/$Curve/proof.json"
            $Entry.proof_sha256 = Get-Sha256 -LiteralPath $Proof
            $Entry.native_beacon_target_signature_verified = $true
            $Entry.independent_ecdsa_verified = $false
        } else {
            if (Test-Path -LiteralPath $Proof) { throw 'An unsuccessful solve left a proof; inspect before using its timing.' }
            $Diagnostic = Get-Content -Raw -LiteralPath (Join-Path $Case 'solve.stderr.log')
            $Diagnostic = [regex]::Replace($Diagnostic, '\s+', ' ')
            if ($Diagnostic -notmatch 'CUDA solver stopped: (time budget|distinguished-point storage cap);') {
                throw 'Unexpected solver failure; inspect solve.stderr.log.'
            }
            $Entry.reason = $Matches[1]
        }
    } catch {
        $Entry.status = 'error'; $Entry.error = $_.Exception.Message
        $Report.runs += $Entry; Save-Results
        throw
    }
    $Report.runs += $Entry; Save-Results
    Write-Host "$Curve : $($Entry.status)"
}
$Report.complete = $true
$Report.all_curves_solved = @($Report.runs | Where-Object { $_.status -ne 'verified-native' }).Count -eq 0
Save-Results
Write-Host "Actual daily solve collection complete: $OutputDirectory. Independent proof audit pending; nothing submitted."
