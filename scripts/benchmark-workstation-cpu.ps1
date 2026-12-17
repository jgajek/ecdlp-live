# One complete original signed daily challenge, timed launch through proof output.
# This collector never submits. Publish only after independent proof audit.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Binary,
    [Parameter(Mandatory)][string]$Beacon,
    [Parameter(Mandatory)][string]$Date,
    [Parameter(Mandatory)][string]$Curve,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [ValidateSet('auto','native','crandall','word-negation','word-seeded','word-seeded-negation','mov','generic')][string]$Backend = 'auto',
    [ValidateRange(1,1024)][int]$Threads = 16,
    [ValidateRange(1,86400)][int]$Seconds = 3600,
    [ValidatePattern('^[A-Za-z0-9_]{1,15}$')][string]$Handle = 'CPU_MEASURE'
)
$ErrorActionPreference = 'Stop'
$null = [datetime]::ParseExact($Date, 'yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture)
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$Beacon = (Resolve-Path -LiteralPath $Beacon).Path
$BeaconData = Get-Content -Raw -LiteralPath $Beacon | ConvertFrom-Json
if (Test-Path -LiteralPath $OutputDirectory) { throw 'Choose a new OutputDirectory' }
$null = New-Item -ItemType Directory -Path $OutputDirectory
$OutputDirectory = (Resolve-Path -LiteralPath $OutputDirectory).Path
$Version = & $Binary --version
if ($LASTEXITCODE -ne 0) { throw 'Cannot read binary version' }
$Report = [ordered]@{
    schema = 'ecdlp-participant/workstation-cpu-single-solve/v1'
    binary_version = [string]$Version
    binary_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $Binary).Hash.ToLowerInvariant()
    date = $Date; round = $BeaconData.round; curve = $Curve; backend = $Backend
    threads = $Threads; seconds_budget = $Seconds; handle = $Handle
    beacon_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $Beacon).Hash.ToLowerInvariant()
    conditions = 'Fresh CPU process and directory; original signed daily target; serial run; wall timer includes launch through proof output; no submission. Independent verification is required before publication.'
    status = 'incomplete'
}
$Report | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $OutputDirectory 'results.json')
Push-Location -LiteralPath $OutputDirectory
$Arguments = @('solve','--curve',$Curve,'--backend',$Backend,'--threads',"$Threads",'--handle',$Handle,'--date',$Date,'--beacon',$Beacon,'--max-seconds',"$Seconds",'--out','proof.json')
if (-not ($Backend -eq 'auto' -and $Curve -in @('ecdlp-36','ecdlp-52','ecdlp-64','ss-36','ss-52'))) {
    $Arguments += @('--checkpoint','checkpoint.json')
}
$Timer = [Diagnostics.Stopwatch]::StartNew()
try {
    $OldPreference = $ErrorActionPreference; $ErrorActionPreference = 'Continue'; $global:LASTEXITCODE = -1
    try {
        & $Binary @Arguments 1> solve.stdout.log 2> solve.stderr.log
        $Exit = $LASTEXITCODE
    } finally { $ErrorActionPreference = $OldPreference }
} finally { $Timer.Stop(); Pop-Location }
if ($Exit -eq 0 -and (Test-Path -LiteralPath (Join-Path $OutputDirectory 'proof.json'))) {
    $Proof = Get-Content -Raw -LiteralPath (Join-Path $OutputDirectory 'proof.json') | ConvertFrom-Json
    if ($Proof.curve_id -cne $Curve -or $Proof.handle -cne $Handle -or $Proof.threads -ne $Threads -or
        $Proof.beacon.round -ne $BeaconData.round -or $Proof.beacon.randomness -cne $BeaconData.randomness -or
        $Proof.beacon.signature -cne $BeaconData.signature) { throw 'Proof identity or beacon mismatch' }
    $OldPreference = $ErrorActionPreference; $ErrorActionPreference = 'Continue'; $global:LASTEXITCODE = -1
    try {
        & $Binary verify (Join-Path $OutputDirectory 'proof.json') 1> (Join-Path $OutputDirectory 'verify.stdout.log') 2> (Join-Path $OutputDirectory 'verify.stderr.log')
        $VerifyExit = $LASTEXITCODE
    } finally { $ErrorActionPreference = $OldPreference }
    if ($VerifyExit -ne 0) { throw 'Native verification failed' }
    $Report.status = 'verified-native'
    $Report.solve_wall_seconds = $Timer.Elapsed.TotalSeconds
    $Report.reported_compute_ms = $Proof.compute_ms
    $Report.proof = 'proof.json'
    $Report.proof_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $OutputDirectory 'proof.json')).Hash.ToLowerInvariant()
} elseif ($Exit -ne 0) {
    if (Test-Path -LiteralPath (Join-Path $OutputDirectory 'proof.json')) { throw 'Failed run left a proof' }
    $Report.reason = ((Get-Content -Raw -LiteralPath (Join-Path $OutputDirectory 'solve.stderr.log')) -replace '\s+', ' ').Trim()
} else { throw 'Successful command did not write a proof' }
$Report | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $OutputDirectory 'results.json')
$Report | ConvertTo-Json -Depth 8
