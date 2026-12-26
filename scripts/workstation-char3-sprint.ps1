# Prearm the two native characteristic-three QPA curves.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Config,
    [switch]$ValidateOnly,
    [switch]$Register,
    [switch]$Parallel,
    [switch]$Prioritize163,
    [datetime]$FirstLocalDate,
    [string]$Date,
    [string]$DryRunBeacon,
    [string]$DryRunDate
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if ($ValidateOnly -and $Register) { throw 'Choose ValidateOnly or Register' }
if ($Parallel -and $Prioritize163) { throw 'Choose Parallel or Prioritize163' }
if ($DryRunBeacon -and ($ValidateOnly -or $Register -or $Date)) { throw 'DryRunBeacon cannot register or override Date' }
if ([bool]$DryRunBeacon -ne [bool]$DryRunDate) { throw 'DryRunBeacon requires DryRunDate' }
$Config = (Resolve-Path -LiteralPath $Config).Path
$Settings = Get-Content -LiteralPath $Config -Raw | ConvertFrom-Json
if ($Settings.schema -ne 'ecdlp-live/workstation-char3-sprint/v1') { throw 'Unexpected Char3 sprint schema' }
foreach ($Key in @('binary', 'binary_sha256', 'version', 'daily_config', 'output_root', 'task_name')) {
    if (-not [string]$Settings.$Key) { throw "Missing Char3 sprint setting: $Key" }
}
if ($Settings.task_name -notmatch '^ecdlp-live-[a-z0-9-]+$') { throw 'Invalid task name' }
$Binary = (Resolve-Path -LiteralPath $Settings.binary).Path
$DailyConfig = (Resolve-Path -LiteralPath $Settings.daily_config).Path
$DailyDirectory = Split-Path -Parent $DailyConfig
$OutputRoot = [IO.Path]::GetFullPath([string]$Settings.output_root)
if (-not [IO.Path]::IsPathRooted([string]$Settings.output_root)) { throw 'Output root must be absolute' }
if ((Get-FileHash -LiteralPath $Binary -Algorithm SHA256).Hash -ne $Settings.binary_sha256) {
    throw 'Pinned Char3 executable hash mismatch'
}
if ((& $Binary --version) -ne $Settings.version) { throw 'Pinned executable version mismatch' }
& $Binary char3-prepare --help *> $null
if ($LASTEXITCODE -ne 0) { throw 'Pinned executable lacks native Char3 QPA' }
$DailySettings = Get-Content -LiteralPath $DailyConfig -Raw | ConvertFrom-Json
if ($DailySettings.schema -ne 'ecdlp-participant/daily-config/v1' -or -not $DailySettings.submit) {
    throw 'Daily runner needs a valid submitting configuration'
}
$Handle = [string]$DailySettings.handle
if ($Handle -notmatch '^[A-Za-z0-9_]{1,15}$') { throw 'Invalid daily handle' }
$StateBase = [string]$DailySettings.state_dir
if (-not [IO.Path]::IsPathRooted($StateBase)) { $StateBase = Join-Path $DailyDirectory $StateBase }
$StateBase = [IO.Path]::GetFullPath($StateBase)
$Tables = @{}
foreach ($Curve in @('char3-163', 'char3-97')) {
    $Entry = $Settings.tables.$Curve
    if (-not $Entry -or -not $Entry.path -or -not $Entry.sha256 -or -not $Entry.glog_sha256) {
        throw "Missing pinned factor base for $Curve"
    }
    $Path = (Resolve-Path -LiteralPath ([string]$Entry.path)).Path
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $Entry.sha256) {
        throw "$Curve factor-base hash mismatch"
    }
    if ((Get-FileHash -LiteralPath ($Path + '.glog') -Algorithm SHA256).Hash -ne $Entry.glog_sha256) {
        throw "$Curve generator-log hash mismatch"
    }
    $Threads = [int]$Entry.threads
    if ($Threads -lt 1 -or $Threads -gt 256) { throw "$Curve thread count must be 1-256" }
    $Tables[$Curve] = @{ Path = $Path; Threads = $Threads }
}

function Write-Sprint([string]$Message) {
    New-Item -ItemType Directory -Path $OutputRoot -Force | Out-Null
    Add-Content -LiteralPath (Join-Path $OutputRoot 'char3-sprint.log') `
        -Value "$([datetimeoffset]::UtcNow.ToString('o')) $Message"
}
function Round-For([string]$Day) {
    $Text = & $Binary daily status --config $DailyConfig --date $Day
    if ($LASTEXITCODE -ne 0) { throw "Cannot obtain daily status for $Day" }
    $Status = $Text | ConvertFrom-Json
    if ($Status.handle -ne $Handle -or [int64]$Status.round -le 0) { throw 'Daily status identity mismatch' }
    return [int64]$Status.round
}
function Confirm-Proof([string]$Curve, [string]$ProofPath) {
    $Saved = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & $Binary verify $ProofPath *> $null
        if ($LASTEXITCODE -ne 0) { throw "$Curve native proof verification failed" }
    } finally { $ErrorActionPreference = $Saved }
}
function Check-ProofIdentity([string]$Curve, [int64]$Round, [string]$ProofPath) {
    $Proof = Get-Content -LiteralPath $ProofPath -Raw | ConvertFrom-Json
    if ($Proof.curve_id -ne $Curve -or $Proof.handle -ne $Handle -or
        [int64]$Proof.beacon.round -ne $Round -or
        $Proof.message -ne "ecdlp.live|v1|$Curve|$Round|$Handle" -or
        $Proof.engine_revision -notmatch '\+char3-qpa-gevermann-') {
        throw "$Curve proof identity mismatch"
    }
    return $Proof
}
function Save-For-Daily([string]$Curve, [int64]$Round, [string]$Day,
                        [string]$ProofPath, $Proof) {
    $Directory = Join-Path (Join-Path $StateBase $Handle) $Day
    New-Item -ItemType Directory -Path $Directory -Force | Out-Null
    $Destination = Join-Path $Directory "$Curve-$Round-$Handle.json"
    if (Test-Path -LiteralPath $Destination) {
        $Existing = Get-Content -LiteralPath $Destination -Raw | ConvertFrom-Json
        if ($Existing.signature_hex -ne $Proof.signature_hex -or
            $Existing.public_key_compressed -ne $Proof.public_key_compressed -or
            [int64]$Existing.beacon.round -ne $Round) {
            throw "Conflicting daily proof for $Curve"
        }
        return
    }
    $Temporary = Join-Path $Directory ('.' + $Curve + '-' + [guid]::NewGuid().ToString('N') + '.tmp')
    try {
        Copy-Item -LiteralPath $ProofPath -Destination $Temporary -ErrorAction Stop
        Move-Item -LiteralPath $Temporary -Destination $Destination -ErrorAction Stop
    } finally { Remove-Item -LiteralPath $Temporary -Force -ErrorAction SilentlyContinue }
}
function Check-Receipt($Receipt, [string]$Curve, [int64]$Round, $Proof) {
    $Submission = $Receipt.submission
    if ($Receipt.ok -ne $true -or [int64]$Submission.id -le 0 -or
        $Submission.curveId -ne $Curve -or $Submission.handle -ne $Handle -or
        [int64]$Submission.round -ne $Round -or
        $Submission.signatureHex -ne $Proof.signature_hex -or
        $Submission.publicKeyHex -ne $Proof.public_key_compressed) {
        throw "$Curve submission receipt does not match proof"
    }
}

if ($ValidateOnly) {
    $Day = [datetimeoffset]::UtcNow.UtcDateTime.Date.AddDays(1).ToString('yyyy-MM-dd')
    Write-Output "Validated $($Settings.version), both public tables, $Handle, $Day round $(Round-For $Day)"
    return
}
if ($Register) {
    if ($FirstLocalDate -eq [datetime]::MinValue) { throw 'Register requires FirstLocalDate' }
    if ([TimeZoneInfo]::Local.Id -ne 'Eastern Standard Time') { throw 'Recurring triggers require Eastern time' }
    $First = $FirstLocalDate.Date.AddHours(18).AddMinutes(55)
    $Second = $FirstLocalDate.Date.AddHours(19).AddMinutes(55)
    if ($First -le [datetime]::Now -and $Second -le [datetime]::Now) {
        throw 'FirstLocalDate has no future sprint trigger'
    }
    if (Get-ScheduledTask -TaskName $Settings.task_name -ErrorAction SilentlyContinue) {
        throw 'Refusing to replace an existing Char3 sprint task'
    }
    $PowerShell = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
    $Arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File "' +
        $PSCommandPath + '" -Config "' + $Config + '"'
    if ($Parallel) { $Arguments += ' -Parallel' }
    if ($Prioritize163) { $Arguments += ' -Prioritize163' }
    $Action = New-ScheduledTaskAction -Execute $PowerShell -Argument $Arguments -WorkingDirectory $DailyDirectory
    $Triggers = @((New-ScheduledTaskTrigger -Daily -At $First),
                  (New-ScheduledTaskTrigger -Daily -At $Second))
    $Principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
    $TaskSettings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit (New-TimeSpan -Minutes 25) `
        -MultipleInstances IgnoreNew -StartWhenAvailable:$false
    Register-ScheduledTask -TaskName $Settings.task_name -Action $Action -Trigger $Triggers `
        -Principal $Principal -Settings $TaskSettings `
        -Description 'Prearmed native Char3 QPA signed solves and direct submission' | Out-Null
    Write-Sprint "Registered $($Settings.task_name) from $($FirstLocalDate.Date.ToString('yyyy-MM-dd')) local"
    return
}

$DryRun = [bool]$DryRunBeacon
if ($DryRun) {
    $Day = [datetime]::ParseExact($DryRunDate, 'yyyy-MM-dd',
        [Globalization.CultureInfo]::InvariantCulture).ToString('yyyy-MM-dd')
    $DryRunBeacon = (Resolve-Path -LiteralPath $DryRunBeacon).Path
    $Beacon = Get-Content -LiteralPath $DryRunBeacon -Raw | ConvertFrom-Json
    $OutputDay = Join-Path $OutputRoot "${Day}-rehearsal"
} elseif ($Date) {
    $Day = [datetime]::ParseExact($Date, 'yyyy-MM-dd',
        [Globalization.CultureInfo]::InvariantCulture).ToString('yyyy-MM-dd')
    $OutputDay = Join-Path $OutputRoot $Day
} else {
    $Now = [datetimeoffset]::UtcNow.UtcDateTime
    $Anchor = $Now.Date.AddDays(1)
    if ($Now -lt $Anchor.AddMinutes(-6) -or $Now -ge $Anchor.AddMinutes(-1)) {
        Write-Sprint "Skipped off-season trigger at $($Now.ToString('o'))"
        return
    }
    $Day = $Anchor.ToString('yyyy-MM-dd')
    $OutputDay = Join-Path $OutputRoot $Day
}
$Round = Round-For $Day
if ($DryRun -and [int64]$Beacon.round -ne $Round) { throw 'Rehearsal beacon has the wrong signed round' }
New-Item -ItemType Directory -Path $OutputDay -Force | Out-Null
$CurveOrder = if ($Prioritize163) { @('char3-163', 'char3-97') }
              else { @('char3-97', 'char3-163') }
Write-Sprint "Starting $Day round $Round dry_run=$DryRun parallel=$Parallel with $($CurveOrder[0]) first"
$Solvers = @{}
$LaunchErrors = @{}
if ($Parallel) {
    # Start both preloaded searches before the beacon. Each solver owns its
    # proof lock and output; the loop below submits the shorter result first.
    foreach ($Curve in @('char3-97', 'char3-163')) {
        $ProofPath = Join-Path $OutputDay "$Curve-$Round-$Handle.json"
        if (Test-Path -LiteralPath $ProofPath) { continue }
        $Arguments = @('solve','--curve',$Curve,'--backend','auto','--field-logs',
            ('"' + $Tables[$Curve].Path + '"'),'--handle',$Handle,'--threads',
            [string]$Tables[$Curve].Threads,'--date',$Day,
            '--preload-field-logs','--beacon-wait-seconds','1200','--out',('"' + $ProofPath + '"'))
        if ($DryRun) { $Arguments += @('--beacon',('"' + $DryRunBeacon + '"')) }
        try {
            $Solvers[$Curve] = Start-Process -FilePath $Binary -ArgumentList $Arguments `
                -WorkingDirectory $OutputDay -RedirectStandardOutput (Join-Path $OutputDay "$Curve.stdout.log") `
                -RedirectStandardError (Join-Path $OutputDay "$Curve.stderr.log") `
                -WindowStyle Hidden -PassThru
        } catch {
            $LaunchErrors[$Curve] = $_.Exception.Message
            Write-Sprint "$Curve parallel launch failed: $($LaunchErrors[$Curve])"
        }
    }
}
$Failed = $false
foreach ($Curve in $CurveOrder) {
    try {
        $ProofPath = Join-Path $OutputDay "$Curve-$Round-$Handle.json"
        if ($Parallel -and $Solvers.ContainsKey($Curve)) {
            $Process = $Solvers[$Curve]
            $Process.WaitForExit()
            $Process.Refresh()
            # Windows PowerShell can discard Start-Process's exit code after
            # the child exits. A complete proof is still checked below.
            if ($null -ne $Process.ExitCode -and $Process.ExitCode -ne 0) {
                throw "$Curve solver exited $($Process.ExitCode); proof recovery remains available"
            }
        }
        if (-not (Test-Path -LiteralPath $ProofPath)) {
            if ($Parallel) {
                if ($LaunchErrors.ContainsKey($Curve)) {
                    throw "$Curve parallel solver failed to start: $($LaunchErrors[$Curve])"
                }
                throw "$Curve parallel solver produced no proof"
            }
            else {
                $Arguments = @('solve','--curve',$Curve,'--backend','auto','--field-logs',
                    $Tables[$Curve].Path,'--handle',$Handle,'--threads',
                    [string]$Tables[$Curve].Threads,'--date',$Day,
                    '--preload-field-logs','--beacon-wait-seconds','1200','--out',$ProofPath)
                if ($DryRun) { $Arguments += @('--beacon',$DryRunBeacon) }
                $Saved = $ErrorActionPreference
                $ErrorActionPreference = 'Continue'
                try {
                    & $Binary @Arguments 1> (Join-Path $OutputDay "$Curve.stdout.log") `
                        2> (Join-Path $OutputDay "$Curve.stderr.log")
                    $Code = $LASTEXITCODE
                } finally { $ErrorActionPreference = $Saved }
            }
            if ($Code -ne 0) { throw "$Curve solver exited $Code; proof recovery remains available" }
        }
        $Proof = Check-ProofIdentity $Curve $Round $ProofPath
        if ($DryRun) {
            Confirm-Proof $Curve $ProofPath
            Write-Sprint "$Curve signed rehearsal proof verified"
            continue
        }
        Save-For-Daily $Curve $Round $Day $ProofPath $Proof
        $ReceiptPath = Join-Path $OutputDay "$Curve-$Round-$Handle-receipt.json"
        if (Test-Path -LiteralPath $ReceiptPath) {
            $Receipt = Get-Content -LiteralPath $ReceiptPath -Raw | ConvertFrom-Json
            Check-Receipt $Receipt $Curve $Round $Proof
        } else {
            $Accepted = $false
            for ($Attempt = 1; $Attempt -le 3 -and -not $Accepted; $Attempt++) {
                $Saved = $ErrorActionPreference
                $ErrorActionPreference = 'Continue'
                try {
                    $Response = & $Binary submit $ProofPath 2> (Join-Path $OutputDay "$Curve.submit-$Attempt.stderr.log")
                    $Code = $LASTEXITCODE
                } finally { $ErrorActionPreference = $Saved }
                if ($Code -eq 0 -and ($Response -join "`n") -match '^Accepted: (\{.*\})$') {
                    $Receipt = $Matches[1] | ConvertFrom-Json
                    Check-Receipt $Receipt $Curve $Round $Proof
                    [IO.File]::WriteAllText($ReceiptPath, ($Receipt | ConvertTo-Json -Depth 16),
                        [Text.UTF8Encoding]::new($false))
                    $Accepted = $true
                } else {
                    Write-Sprint "$Curve submission attempt $Attempt failed; same proof will be retried"
                    if ($Attempt -lt 3) { Start-Sleep -Seconds 2 }
                }
            }
            if (-not $Accepted) { throw "$Curve saved proof has no confirmed site receipt" }
        }
        # `submit` verifies the complete proof before its HTTP request. Keep
        # this separate verifier as a post-receipt audit, outside the site clock.
        Confirm-Proof $Curve $ProofPath
        Write-Sprint "$Curve accepted as proof #$($Receipt.submission.id)"
    } catch {
        $Failed = $true
        Write-Sprint "$Curve failed: $($_.Exception.Message)"
    }
}
if ($Failed) { throw 'Char3 sprint needs recovery; inspect saved proofs and logs' }
if ($DryRun) { Write-Sprint 'Both signed historical proofs reverified; none submitted' }
else { Write-Sprint "Both $Day Char3 proofs submitted and reverified" }
