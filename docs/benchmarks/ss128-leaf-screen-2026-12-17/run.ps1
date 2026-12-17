param([switch]$PreflightOnly)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$Root = 'C:\Users\jgaje\ecdlp-live-runtime'
$Launcher = Join-Path $Root 'experiments\workstation-logged-process.ps1'
if ((Get-FileHash -LiteralPath $Launcher -Algorithm SHA256).Hash.ToLowerInvariant() -ne
    'd084513ab231d118023545364731bc5fe53300113f8b2ebf3b164706118cad9a') {
    throw 'Workstation process launcher SHA-256 mismatch'
}
. $Launcher
$Dir = Join-Path $Root 'experiments\ss128-leaf-current-2026-12-17'
$Baseline = Join-Path $Root 'v0.7.47-staged\cpu\ecdlp-participant-v0.7.47-x86_64-pc-windows-msvc\ecdlp.exe'
$Candidate = Join-Path $Dir 'candidate.exe'
$Config = Get-Content -Raw (Join-Path $Root 'daily-ss128\daily-v0.7.37.json') | ConvertFrom-Json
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
    $Actual = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($Actual -ne $Expected) { throw "SHA-256 mismatch: $Path" }
}

Assert-Hash $Baseline '5e0e9ca923a902752f8e7a158157b238171bcf0d02dfcbc59023e09450adf0ca'
Assert-Hash $Candidate 'acc8da838e7807ccfb12fe1e6de166497fe457b6dad9e5ed10eeb83100ccbd00'
if ((& $Baseline --version) -ne 'ecdlp 0.7.47' -or
    (& $Candidate --version) -ne 'ecdlp 0.7.47') { throw 'Executable version mismatch' }
foreach ($Path in @($Logs, (Join-Path $Template 'forest.json'),
        (Join-Path $Template 'field-results\generator.json'))) {
    if (-not (Test-Path -LiteralPath $Path)) { throw "Missing certified field-log input: $Path" }
}
$Rounds = @{'2026-12-17' = 34887412; '2026-12-15' = 34829812}
foreach ($Date in $Rounds.Keys) {
    $Beacon = Join-Path $Root "daily\state\jgajek\$Date\beacon.json"
    if (-not (Test-Path -LiteralPath $Beacon) -or
        (Get-Content -Raw -LiteralPath $Beacon | ConvertFrom-Json).round -ne $Rounds[$Date]) {
        throw "Missing or mismatched signed beacon for $Date"
    }
}
if ($PreflightOnly) {
    Write-Output 'PREFLIGHT=pass'
    return
}

# Run after the earlier December 13 pair has finished.
# The GPU may run independently; each CPU variant sees the same live environment.
$NotBefore = ([datetimeoffset]'2026-12-17T08:25:00Z').UtcDateTime
$LastStart = ([datetimeoffset]'2026-12-17T09:10:00Z').UtcDateTime
if ([datetime]::UtcNow -lt $NotBefore) { throw 'Comparison started before the safe window' }
while ($true) {
    if ([datetime]::UtcNow -gt $LastStart) { throw 'SS-128 daily solver did not release the CPU in time' }
    $Processes = @(Get-CimInstance Win32_Process -Filter "Name = 'ecdlp.exe'")
    $SS = @($Processes | Where-Object { $_.CommandLine -match 'solve --curve ss-128' })
    if ($SS.Count -eq 0) { break }
    Start-Sleep -Seconds 20
}
if (Test-Path -LiteralPath $ResultsDir) { throw 'Comparison output already exists' }
New-Item -ItemType Directory -Path $ResultsDir | Out-Null

$Results = @()
foreach ($Case in @(
    @{Date='2026-12-17'; Name='candidate'; Binary=$Candidate},
    @{Date='2026-12-17'; Name='baseline'; Binary=$Baseline},
    @{Date='2026-12-15'; Name='baseline'; Binary=$Baseline},
    @{Date='2026-12-15'; Name='candidate'; Binary=$Candidate}
)) {
    if ([datetime]::UtcNow -gt ([datetimeoffset]'2026-12-17T10:30:00Z').UtcDateTime) {
        throw 'Comparison stopped at its four-case cutoff'
    }
    $Active = @(Get-CimInstance Win32_Process -Filter "Name = 'ecdlp.exe'" |
        Where-Object { $_.CommandLine -match 'solve --curve ss-128' })
    if ($Active.Count -ne 0) { throw 'A live SS-128 solve appeared during comparison' }
    $Run = Join-Path $ResultsDir "$($Case.Date)-$($Case.Name)"
    New-Item -ItemType Directory -Path $Run | Out-Null
    $Forest = Join-Path $Run 'forest'
    $Cache = Join-Path $Forest 'field-results'
    New-Item -ItemType Directory -Path $Cache | Out-Null
    Copy-Item -LiteralPath (Join-Path $Template 'forest.json') -Destination (Join-Path $Forest 'forest.json')
    Copy-Item -LiteralPath (Join-Path $Template 'field-results\generator.json') -Destination (Join-Path $Cache 'generator.json')
    if (@(Get-ChildItem -LiteralPath $Cache -File).Count -ne 1) {
        throw 'Fresh cache contains a target answer'
    }
    $Beacon = Join-Path $Root "daily\state\jgajek\$($Case.Date)\beacon.json"
    $Proof = Join-Path $Run 'proof.json'
    $Out = Join-Path $Run 'stdout.log'
    $Err = Join-Path $Run 'stderr.log'
    $Arguments = @('solve','--curve','ss-128','--handle','jgajek','--date',$Case.Date,
        '--beacon',$Beacon,'--field-logs',$Logs,'--sieve-descent',$Forest,
        '--preload-field-logs','--preload-seconds','300','--beacon-wait-seconds','60',
        '--threads','16','--max-seconds','600','--sieve-trials','10000000','--out',$Proof)
    $Clock = [Diagnostics.Stopwatch]::StartNew()
    $Process = Start-LoggedProcess $Case.Binary $Arguments $Out $Err $Run
    if (-not $Process.WaitForExit(900000)) {
        Stop-ProcessTree $Process.Id
        throw "$($Case.Date) $($Case.Name) exceeded the 900-second wall limit"
    }
    $Clock.Stop()
    $Process.Refresh()
    if ($Process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $Proof)) {
        throw "$($Case.Date) $($Case.Name) failed: exit $($Process.ExitCode)"
    }
    & $Baseline verify $Proof *> $null
    if ($LASTEXITCODE -ne 0) { throw 'Native proof verification failed' }
    & $Candidate verify $Proof *> $null
    if ($LASTEXITCODE -ne 0) { throw 'Candidate proof verification failed' }
    # The independent Python ECDSA audit runs on the collected proof artifacts
    # after this SYSTEM task finishes; this workstation has no system Python.
    $Line = Get-Content -LiteralPath $Err | Where-Object { $_.StartsWith('Curve-log search: ') } | Select-Object -Last 1
    if (-not $Line) { throw 'Target-search telemetry missing' }
    $Telemetry = $Line.Substring('Curve-log search: '.Length) | ConvertFrom-Json
    $Data = Get-Content -Raw -LiteralPath $Proof | ConvertFrom-Json
    if ($Data.curve_id -ne 'ss-128' -or $Data.handle -ne 'jgajek' -or
        $Data.beacon.round -ne $Rounds[$Case.Date] -or
        $Telemetry.trials[0] -ne 0 -or $Telemetry.trials[1] -le 0) {
        throw 'Proof identity mismatch or target answer was cached'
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
foreach ($Date in $Rounds.Keys) {
    $Pair = @($Results | Where-Object { $_.date -eq $Date })
    if ($Pair.Count -ne 2 -or $Pair[0].public_key -ne $Pair[1].public_key -or
        $Pair[0].message -ne $Pair[1].message -or $Pair[0].signature -ne $Pair[1].signature) {
        throw "Signed target or proof differs within the $Date pair"
    }
}
Write-Output 'COMPARISON=complete'
