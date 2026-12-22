# Prearm six small-curve CUDA solves before every UTC midnight on a Windows GPU.
# The existing native daily runner remains responsible for recovery and other curves.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Config,
    [switch]$ValidateOnly,
    [switch]$Register,
    [datetime]$FirstLocalDate,
    [string]$DryRunBeacon,
    [string]$DryRunDate
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if ($ValidateOnly -and $Register) { throw 'Choose ValidateOnly or Register' }
if ($DryRunBeacon -and ($ValidateOnly -or $Register)) { throw 'DryRunBeacon cannot register or only validate' }
if ([bool]$DryRunBeacon -ne [bool]$DryRunDate) { throw 'DryRunBeacon requires DryRunDate' }
$Config = (Resolve-Path -LiteralPath $Config).Path
$Settings = Get-Content -LiteralPath $Config -Raw | ConvertFrom-Json
if ($Settings.schema -ne 'ecdlp-live/workstation-record-sprint/v1') { throw 'Unexpected sprint configuration schema' }
foreach ($Key in @('binary', 'binary_sha256', 'version', 'nvrtc_bin', 'daily_config',
                   'cache64', 'cache68', 'output_root', 'task_name')) {
    if (-not [string]$Settings.$Key) { throw "Missing sprint setting: $Key" }
}
if ($Settings.task_name -notmatch '^ecdlp-live-[a-z0-9-]+$') { throw 'Invalid sprint task name' }
$Binary = (Resolve-Path -LiteralPath $Settings.binary).Path
$NvrtcBin = (Resolve-Path -LiteralPath $Settings.nvrtc_bin).Path
$DailyConfig = (Resolve-Path -LiteralPath $Settings.daily_config).Path
$Cache64 = (Resolve-Path -LiteralPath $Settings.cache64).Path
$Cache68 = (Resolve-Path -LiteralPath $Settings.cache68).Path
$OutputRoot = [IO.Path]::GetFullPath([string]$Settings.output_root)
$Daily = Split-Path -Parent $DailyConfig
if (-not (Test-Path -LiteralPath (Join-Path $NvrtcBin 'nvrtc64_120_0.dll'))) { throw 'NVRTC runtime is missing' }
if (-not (Get-ChildItem -LiteralPath $NvrtcBin -Filter 'nvrtc-builtins64_*.dll' -File | Select-Object -First 1)) {
    throw 'Matching NVRTC builtins are missing'
}
if ((Get-FileHash -Algorithm SHA256 -LiteralPath $Binary).Hash -ne $Settings.binary_sha256) {
    throw 'Pinned CUDA binary hash mismatch'
}
if ((& $Binary --version) -ne $Settings.version) { throw 'Pinned CUDA binary version mismatch' }
$DailySettings = Get-Content -LiteralPath $DailyConfig -Raw | ConvertFrom-Json
if ($DailySettings.schema -ne 'ecdlp-participant/daily-config/v1' -or -not $DailySettings.submit) {
    throw 'Daily runner must have a valid submitting configuration'
}
$Handle = [string]$DailySettings.handle
if (-not $Handle) { throw 'Daily runner has no handle' }
$StateBase = [string]$DailySettings.state_dir
if (-not [IO.Path]::IsPathRooted($StateBase)) { $StateBase = Join-Path $Daily $StateBase }
$StateBase = [IO.Path]::GetFullPath($StateBase)
$ConfigDirectory = Split-Path -Parent $Config
$Log = Join-Path $ConfigDirectory 'workstation-record-sprint.log'

function Write-Sprint([string]$Message) {
    Add-Content -LiteralPath $Log -Value "$([datetime]::UtcNow.ToString('o')) $Message"
}
function Round-For([string]$Day) {
    $Text = & $Binary daily status --config $DailyConfig --date $Day
    if ($LASTEXITCODE -ne 0) { throw "Cannot obtain daily status for $Day" }
    $Status = $Text | ConvertFrom-Json
    if ($Status.handle -ne $Handle -or [int64]$Status.round -le 0) { throw 'Daily status identity mismatch' }
    foreach ($Curve in @('ecdlp-36', 'ss-36', 'ecdlp-52', 'ss-52', 'ecdlp-64', 'ss-68')) {
        if ($Curve -notin @($Status.jobs | ForEach-Object { $_.curve })) {
            throw "Daily runner does not cover sprint curve $Curve"
        }
    }
    return [int64]$Status.round
}
function Save-For-Daily([string]$Curve, [int64]$Round, [string]$Day, [string]$ProofPath) {
    $Proof = Get-Content -LiteralPath $ProofPath -Raw | ConvertFrom-Json
    if ($Proof.curve_id -ne $Curve -or $Proof.handle -ne $Handle -or
        [int64]$Proof.beacon.round -ne $Round -or
        $Proof.message -ne "ecdlp.live|v1|$Curve|$Round|$Handle") {
        throw "Sprint proof identity mismatch for $Curve"
    }
    $StateDir = Join-Path (Join-Path $StateBase $Handle) $Day
    New-Item -ItemType Directory -Path $StateDir -Force | Out-Null
    $Destination = Join-Path $StateDir "$Curve-$Round-$Handle.json"
    if (Test-Path -LiteralPath $Destination) {
        $Existing = Get-Content -LiteralPath $Destination -Raw | ConvertFrom-Json
        if ($Existing.curve_id -ne $Curve -or $Existing.handle -ne $Handle -or
            [int64]$Existing.beacon.round -ne $Round -or
            $Existing.public_key_compressed -ne $Proof.public_key_compressed -or
            $Existing.signature_hex -ne $Proof.signature_hex) {
            throw "Different daily proof already exists for $Curve"
        }
        Write-Sprint "Daily proof already matches for $Curve"
        return
    }
    $Temporary = Join-Path $StateDir ('.' + $Curve + '-' + [guid]::NewGuid().ToString('N') + '.tmp')
    try {
        Copy-Item -LiteralPath $ProofPath -Destination $Temporary -ErrorAction Stop
        Move-Item -LiteralPath $Temporary -Destination $Destination -ErrorAction Stop
    } finally {
        Remove-Item -LiteralPath $Temporary -Force -ErrorAction SilentlyContinue
    }
    Write-Sprint "Saved verified proof for daily recovery: $Destination"
}

if ($ValidateOnly) {
    $Day = [datetime]::UtcNow.Date.AddDays(1).ToString('yyyy-MM-dd')
    $Round = Round-For $Day
    Write-Output "Validated $($Settings.version), two public caches, daily handle $Handle and $Day round $Round"
    return
}
if ($Register) {
    if ($FirstLocalDate -eq [datetime]::MinValue) { throw 'Register requires FirstLocalDate' }
    if ($FirstLocalDate.Date -le [datetime]::Now.Date) { throw 'FirstLocalDate must be in the future' }
    if ([TimeZoneInfo]::Local.Id -ne 'Eastern Standard Time') {
        throw 'Recurring sprint triggers require the workstation Eastern time zone'
    }
    if (Get-ScheduledTask -TaskName $Settings.task_name -ErrorAction SilentlyContinue) {
        throw 'Refusing to replace an existing sprint task'
    }
    $PowerShell = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
    $Arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File "' +
        $PSCommandPath + '" -Config "' + $Config + '"'
    $Action = New-ScheduledTaskAction -Execute $PowerShell -Argument $Arguments -WorkingDirectory $Daily
    # One trigger covers Eastern winter time, one Eastern summer time. The UTC
    # guard below makes the off-season trigger a harmless, successful skip.
    $Triggers = @(
        (New-ScheduledTaskTrigger -Daily -At $FirstLocalDate.Date.AddHours(18).AddMinutes(55)),
        (New-ScheduledTaskTrigger -Daily -At $FirstLocalDate.Date.AddHours(19).AddMinutes(55))
    )
    $Principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
    $TaskSettings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit (New-TimeSpan -Minutes 20) `
        -MultipleInstances IgnoreNew -StartWhenAvailable:$false
    Register-ScheduledTask -TaskName $Settings.task_name -Action $Action -Trigger $Triggers `
        -Principal $Principal -Settings $TaskSettings `
        -Description 'Prearmed six-curve signed CUDA sprint with direct workstation submission' | Out-Null
    Write-Sprint "Registered $($Settings.task_name) starting $($FirstLocalDate.Date.ToString('yyyy-MM-dd')) local"
    return
}

$DryRun = [bool]$DryRunBeacon
if ($DryRun) {
    $DryRunBeacon = (Resolve-Path -LiteralPath $DryRunBeacon).Path
    $Day = [datetime]::ParseExact($DryRunDate, 'yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture).ToString('yyyy-MM-dd')
    $Round = Round-For $Day
    $Beacon = Get-Content -LiteralPath $DryRunBeacon -Raw | ConvertFrom-Json
    if ([int64]$Beacon.round -ne $Round) { throw 'Rehearsal beacon has the wrong signed round' }
    $OutputDay = Join-Path $OutputRoot "${Day}-rehearsal"
} else {
    $Now = [datetime]::UtcNow
    $Anchor = $Now.Date.AddDays(1)
    if ($Now -lt $Anchor.AddMinutes(-6) -or $Now -ge $Anchor.AddMinutes(-1)) {
        Write-Sprint "Skipped off-season trigger at $($Now.ToString('o'))"
        return
    }
    $Day = $Anchor.ToString('yyyy-MM-dd')
    $Round = Round-For $Day
    $OutputDay = Join-Path $OutputRoot $Day
}
$FreeOutput = & nvidia-smi --query-gpu=memory.free --format=csv,noheader,nounits
if ($LASTEXITCODE -ne 0 -or $FreeOutput -notmatch '^\s*(\d+)') { throw 'Cannot measure available GPU memory' }
$FreeMiB = [int]$Matches[1]
if ($FreeMiB -lt 22000) { throw "Insufficient co-resident GPU memory: $FreeMiB MiB free" }
if (Test-Path -LiteralPath $OutputDay) { throw "Refusing to replace existing sprint output: $OutputDay" }
New-Item -ItemType Directory -Path $OutputDay -Force | Out-Null
$env:PATH = "$NvrtcBin;$env:PATH"
$Specs = @(
    @{ Name = 'small'; Curves = @('ecdlp-36','ss-36','ecdlp-52','ss-52'); Options = @('--cuda-small-curves','--cuda-52-baby-bits','26') },
    @{ Name = 'ecdlp-64'; Curves = @('ecdlp-64'); Options = @('--cuda-precomputed-64','--precomp-table-bits','29','--precomp-table-cache',$Cache64) },
    @{ Name = 'ss-68'; Curves = @('ss-68'); Options = @('--cuda-precomputed-68','--precomp-table-bits','27','--precomp-table-cache',$Cache68,'--gpu-threads','65536') }
)
Write-Sprint "Starting $Day round $Round with $FreeMiB MiB free; dry_run=$DryRun; daily runner remains active"
$Children = @()
try {
    foreach ($Spec in $Specs) {
        $Destination = Join-Path $OutputDay $Spec.Name
        $Arguments = @('record-sprint','--handle',$Handle,'--out-dir',$Destination) + $Spec.Options
        if ($DryRun) { $Arguments += @('--dry-run-beacon',$DryRunBeacon) }
        $Quoted = ($Arguments | ForEach-Object { '"' + ([string]$_).Replace('"','\"') + '"' }) -join ' '
        $Child = Start-Process -FilePath $Binary -ArgumentList $Quoted -WorkingDirectory $Daily `
            -RedirectStandardOutput (Join-Path $OutputDay "$($Spec.Name).stdout.log") `
            -RedirectStandardError (Join-Path $OutputDay "$($Spec.Name).stderr.log") `
            -WindowStyle Hidden -PassThru
        $Children += @{ Name = $Spec.Name; Process = $Child }
        Write-Sprint "Started $($Spec.Name) PID $($Child.Id)"
    }
    $Deadline = [datetime]::UtcNow.AddMinutes(12)
    while (@($Children | Where-Object { -not $_.Process.HasExited }).Count -gt 0 -and
           [datetime]::UtcNow -lt $Deadline) { Start-Sleep -Seconds 2 }
    $Failed = $false
    foreach ($Child in $Children) {
        if (-not $Child.Process.HasExited) {
            Stop-Process -Id $Child.Process.Id -Force -ErrorAction SilentlyContinue
            $Child.Process.WaitForExit()
            Write-Sprint "Stopped overdue $($Child.Name) PID $($Child.Process.Id)"
            $Failed = $true
        }
        $Child.Process.WaitForExit()
        if ($null -ne $Child.Process.ExitCode -and $Child.Process.ExitCode -ne 0) {
            Write-Sprint "$($Child.Name) exited $($Child.Process.ExitCode)"
            $Failed = $true
        }
    }
    foreach ($Spec in $Specs) {
        foreach ($Curve in $Spec.Curves) {
            $Destination = Join-Path $OutputDay $Spec.Name
            $ProofPath = Join-Path $Destination "$Curve-$Round-$Handle.json"
            $OutcomePath = Join-Path $Destination "$Curve-$Round-$Handle-outcome.json"
            if (-not (Test-Path -LiteralPath $ProofPath) -or -not (Test-Path -LiteralPath $OutcomePath)) {
                Write-Sprint "Missing proof or outcome for $Curve"
                $Failed = $true
                continue
            }
            & $Binary verify $ProofPath *> $null
            if ($LASTEXITCODE -ne 0) { Write-Sprint "Native verification failed for $Curve"; $Failed = $true; continue }
            $Outcome = Get-Content -LiteralPath $OutcomePath -Raw | ConvertFrom-Json
            Write-Sprint "$Curve $($Outcome.status) proof=$ProofPath"
            if ($DryRun) {
                if ($Outcome.status -ne 'dry-run-verified' -or $null -ne $Outcome.receipt) { $Failed = $true }
            } else {
                try { Save-For-Daily $Curve $Round $Day $ProofPath }
                catch { Write-Sprint "Recovery handoff failed for $Curve : $($_.Exception.Message)"; $Failed = $true }
                if ($Outcome.status -notin @('under-prior-record','accepted-outside-record','accepted-without-record-snapshot')) {
                    $Failed = $true
                } elseif ($Outcome.receipt.ok -ne $true -or
                          $Outcome.receipt.submission.curveId -ne $Curve -or
                          $Outcome.receipt.submission.handle -ne $Handle -or
                          [int64]$Outcome.receipt.submission.round -ne $Round) {
                    Write-Sprint "Accepted receipt identity mismatch for $Curve"
                    $Failed = $true
                }
            }
        }
    }
    if ($Failed) { throw 'Some sprint results need recovery; inspect outcomes and logs' }
    if ($DryRun) { Write-Sprint "All six $Day signed rehearsal proofs reverified; none submitted" }
    else { Write-Sprint "All six $Day signed proofs accepted and reverified" }
} catch {
    Write-Sprint "Sprint failed: $($_.Exception.Message)"
    throw
} finally {
    foreach ($Child in @($Children)) {
        if ($null -ne $Child.Process -and -not $Child.Process.HasExited) {
            Stop-Process -Id $Child.Process.Id -Force -ErrorAction SilentlyContinue
            $Child.Process.WaitForExit()
        }
    }
}
