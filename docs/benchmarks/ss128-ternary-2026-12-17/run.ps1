param(
    [Parameter(Mandatory = $true)][string]$BaselineSha,
    [Parameter(Mandatory = $true)][string]$CandidateSha,
    [switch]$PreflightOnly
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Root = 'C:\Users\jgaje\ecdlp-live-runtime'
$Dir = Join-Path $Root 'experiments\ss128-ternary-current-2026-12-17'
$Launcher = Join-Path $Root 'experiments\workstation-logged-process.ps1'
$Baseline = Join-Path $Root 'v0.7.48-staged\cpu\ecdlp-participant-v0.7.48-x86_64-pc-windows-msvc\ecdlp.exe'
$Candidate = Join-Path $Dir 'candidate.exe'
$Config = Get-Content -LiteralPath (Join-Path $Root 'daily-ss128\daily-v0.7.37.json') -Raw | ConvertFrom-Json
$Logs = $Config.field_logs.'ss-128'.logs
$Template = $Config.field_logs.'ss-128'.descent_directory
$ResultsDir = Join-Path $Dir 'signed-comparison'
$Failure = Join-Path $Dir 'benchmark-failure.log'
trap {
    Add-Content -LiteralPath $Failure -Value "$([datetime]::UtcNow.ToString('o')) $($_ | Out-String)"
    break
}
function Assert-Hash([string]$Path, [string]$Expected) {
    if (-not (Test-Path -LiteralPath $Path)) { throw "Missing input: $Path" }
    $actual = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $Expected) { throw "SHA-256 mismatch: $Path" }
}
Assert-Hash $Launcher 'd084513ab231d118023545364731bc5fe53300113f8b2ebf3b164706118cad9a'
Assert-Hash $Baseline $BaselineSha
Assert-Hash $Candidate $CandidateSha
if ((& $Baseline --version) -ne 'ecdlp 0.7.48' -or
    (& $Candidate --version) -ne 'ecdlp 0.7.48') { throw 'Executable version mismatch' }
foreach ($Path in @($Logs, (Join-Path $Template 'forest.json'),
        (Join-Path $Template 'field-results\generator.json'))) {
    if (-not (Test-Path -LiteralPath $Path)) { throw "Missing certified input: $Path" }
}
$Rounds = @{'2026-12-17' = 34887412; '2026-12-15' = 34829812}
function Original-Path([string]$Date) {
    if ($Date -eq '2026-12-15') {
        return Join-Path $Root 'experiments\ss128-leaf-current-2026-12-17\signed-comparison\2026-12-15-candidate\proof.json'
    }
    return Join-Path $Root "daily-ss128\state\jgajek\$Date\ss-128-$($Rounds[$Date])-jgajek.json"
}
foreach ($Date in $Rounds.Keys) {
    $Beacon = Join-Path $Root "daily\state\jgajek\$Date\beacon.json"
    $Original = Original-Path $Date
    if (-not (Test-Path -LiteralPath $Beacon) -or
        (Get-Content -LiteralPath $Beacon -Raw | ConvertFrom-Json).round -ne $Rounds[$Date] -or
        -not (Test-Path -LiteralPath $Original)) {
        throw "Missing signed target or original proof for $Date"
    }
    & $Baseline verify $Original *> $null
    if ($LASTEXITCODE -ne 0) { throw "Original proof failed verification for $Date" }
}
Assert-Hash (Original-Path '2026-12-15') 'e3e255bec0bc217900ea4d1448d67569e0cbe37b3982c654d8239caa59190a35'
if ($PreflightOnly) { Write-Output 'PREFLIGHT=pass'; return }
if (Test-Path -LiteralPath $ResultsDir) { throw 'Comparison output already exists' }
. $Launcher
New-Item -ItemType Directory -Path $ResultsDir | Out-Null
$Results = @()
foreach ($Case in @(
    @{Date='2026-12-17'; Name='candidate'; Binary=$Candidate},
    @{Date='2026-12-17'; Name='baseline'; Binary=$Baseline},
    @{Date='2026-12-15'; Name='baseline'; Binary=$Baseline},
    @{Date='2026-12-15'; Name='candidate'; Binary=$Candidate}
)) {
    $active = @(Get-CimInstance Win32_Process -Filter "Name = 'ecdlp.exe'" |
        Where-Object { $_.CommandLine -match 'solve --curve ss-128' })
    if ($active.Count -ne 0) { throw 'A live SS-128 solve appeared during comparison' }
    $Run = Join-Path $ResultsDir "$($Case.Date)-$($Case.Name)"
    New-Item -ItemType Directory -Path $Run | Out-Null
    $Forest = Join-Path $Run 'forest'
    $Cache = Join-Path $Forest 'field-results'
    New-Item -ItemType Directory -Path $Cache | Out-Null
    Copy-Item -LiteralPath (Join-Path $Template 'forest.json') -Destination (Join-Path $Forest 'forest.json')
    Copy-Item -LiteralPath (Join-Path $Template 'field-results\generator.json') -Destination (Join-Path $Cache 'generator.json')
    if (@(Get-ChildItem -LiteralPath $Cache -File).Count -ne 1) { throw 'Fresh cache has a target answer' }
    $Beacon = Join-Path $Root "daily\state\jgajek\$($Case.Date)\beacon.json"
    $Original = Original-Path $Case.Date
    $Proof = Join-Path $Run 'proof.json'
    $Out = Join-Path $Run 'stdout.log'
    $Err = Join-Path $Run 'stderr.log'
    $Arguments = @('solve','--curve','ss-128','--handle','jgajek','--date',$Case.Date,
        '--beacon',$Beacon,'--field-logs',$Logs,'--sieve-descent',$Forest,
        '--preload-field-logs','--preload-seconds','300','--beacon-wait-seconds','60',
        '--threads','16','--max-seconds','1200','--sieve-trials','10000000','--out',$Proof)
    $Clock = [Diagnostics.Stopwatch]::StartNew()
    $Process = Start-LoggedProcess $Case.Binary $Arguments $Out $Err $Run
    if (-not $Process.WaitForExit(1800000)) {
        Stop-ProcessTree $Process.Id
        throw "$($Case.Date) $($Case.Name) exceeded the 30-minute wall limit"
    }
    $Clock.Stop()
    $Process.Refresh()
    if ($Process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $Proof)) {
        throw "$($Case.Date) $($Case.Name) failed: exit $($Process.ExitCode)"
    }
    & $Baseline verify $Proof *> $null
    if ($LASTEXITCODE -ne 0) { throw 'Baseline proof verification failed' }
    & $Candidate verify $Proof *> $null
    if ($LASTEXITCODE -ne 0) { throw 'Candidate proof verification failed' }
    $Line = Get-Content -LiteralPath $Err | Where-Object { $_.StartsWith('Curve-log search: ') } | Select-Object -Last 1
    if (-not $Line) { throw 'Target-search telemetry missing' }
    $Telemetry = $Line.Substring('Curve-log search: '.Length) | ConvertFrom-Json
    $Data = Get-Content -LiteralPath $Proof -Raw | ConvertFrom-Json
    $Expected = Get-Content -LiteralPath $Original -Raw | ConvertFrom-Json
    if ($Data.curve_id -ne 'ss-128' -or $Data.handle -ne 'jgajek' -or
        $Data.beacon.round -ne $Rounds[$Case.Date] -or
        $Data.public_key_compressed -ne $Expected.public_key_compressed -or
        $Data.message -ne $Expected.message -or $Data.signature_hex -ne $Expected.signature_hex -or
        $Telemetry.trials[0] -ne 0 -or $Telemetry.trials[1] -le 0) {
        throw 'Signed target mismatch or target answer was cached'
    }
    $Results += [pscustomobject]@{
        date=$Case.Date; name=$Case.Name; wall_ms=$Clock.ElapsedMilliseconds
        compute_ms=$Data.compute_ms; trials=$Telemetry.trials
        binary_sha256=(Get-FileHash -LiteralPath $Case.Binary -Algorithm SHA256).Hash.ToLowerInvariant()
        proof_sha256=(Get-FileHash -LiteralPath $Proof -Algorithm SHA256).Hash.ToLowerInvariant()
        public_key=$Data.public_key_compressed; message=$Data.message
        signature=$Data.signature_hex; proof=$Proof
    }
    $Results | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $ResultsDir 'results.json') -Encoding utf8
}
Write-Output 'COMPARISON=complete'
