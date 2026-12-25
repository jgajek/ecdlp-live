# Advance the reusable ECDLP-96 CUDA generator table after the daily ECDLP-96
# solve, and optionally after BN-96 to avoid GPU contention.
# A bounded invocation leaves a checksummed partial table for tomorrow.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$DailyConfig,
    [Parameter(Mandatory = $true)][string]$TableCache,
    [Parameter(Mandatory = $true)][string]$NvrtcBin,
    [ValidateRange(1, 86400)][int]$MaxBuildSeconds = 86400,
    [ValidateRange(1, 86400)][int]$MinBuildSeconds = 1800,
    [ValidateRange(1024, 24564)][int]$MinFreeGpuMiB = 20000,
    [ValidateRange(1, 1440)][int]$CutoffMinutesBeforeMidnight = 35,
    [string]$SerialBn96FromUtcDate,
    [switch]$GenericArithmetic,
    [switch]$PlanOnly
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if ($MinBuildSeconds -gt $MaxBuildSeconds) { throw 'Minimum build time exceeds maximum' }
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$DailyConfig = (Resolve-Path -LiteralPath $DailyConfig).Path
$NvrtcBin = (Resolve-Path -LiteralPath $NvrtcBin).Path
$TableCache = [IO.Path]::GetFullPath($TableCache)
$cacheDir = Split-Path -Parent $TableCache
$utcDate = [datetime]::UtcNow.Date
$cutoff = $utcDate.AddDays(1).AddMinutes(-$CutoffMinutesBeforeMidnight)
$settings = Get-Content -LiteralPath $DailyConfig -Raw | ConvertFrom-Json
if ($settings.curves -notcontains 'ecdlp-96' -or -not $settings.submit) {
    throw 'Daily configuration must submit ECDLP-96'
}
$serialBn96 = $false
if ($SerialBn96FromUtcDate) {
    if ($settings.curves -notcontains 'bn-96') { throw 'Serial BN-96 requires BN-96 in the daily configuration' }
    $firstSerialDate = [datetime]::ParseExact($SerialBn96FromUtcDate, 'yyyy-MM-dd',
        [Globalization.CultureInfo]::InvariantCulture)
    $serialBn96 = $utcDate -ge $firstSerialDate
}
$cacheExists = Test-Path -LiteralPath $TableCache
if ($cacheExists -and -not $PlanOnly) {
    # The native command will verify the full cache again. Avoid starting a
    # multi-hour task for a published table.
    Write-Output "Complete table candidate already exists: $TableCache"
    return
}
function Get-GpuFreeMiB {
    $lines = @(& nvidia-smi --id=0 --query-gpu=memory.free --format=csv,noheader,nounits)
    if ($LASTEXITCODE -ne 0 -or $lines.Count -ne 1 -or
        [string]$lines[0] -notmatch '^\s*(\d+)\s*$') {
        throw 'Cannot read RTX workstation GPU free memory'
    }
    return [int]$Matches[1]
}
function Get-DailyLongJobs {
    $json = & $Binary daily status --config $DailyConfig --date $utcDate.ToString('yyyy-MM-dd')
    if ($LASTEXITCODE -ne 0) { throw 'Cannot read the daily ECDLP-96 state' }
    $status = $json | ConvertFrom-Json
    $p96 = @($status.jobs | Where-Object curve -eq 'ecdlp-96')
    if ($p96.Count -ne 1) { throw 'Daily state has no unique ECDLP-96 job' }
    $bn96 = @($status.jobs | Where-Object curve -eq 'bn-96')
    if ($serialBn96 -and $bn96.Count -ne 1) { throw 'Daily state has no unique BN-96 job' }
    return [pscustomobject]@{ P96 = $p96[0]; BN96 = if ($bn96.Count -eq 1) { $bn96[0] } else { $null } }
}
function Test-DailyJobDone($Job) {
    if (-not $Job -or $Job.process_lock_held) { return $false }
    # A verified proof can be awaiting only network submission or retry.
    if ($Job.status -in @('submitted', 'submission-pending', 'solved')) { return $true }
    # A stopped job with unused budget can be resumed by the daily runner.
    return ($Job.status -eq 'stopped' -and
        [int64]$Job.budget_used_ms -ge 1000 * [int64]$Job.budget_seconds)
}
if ($PlanOnly) {
    $jobs = Get-DailyLongJobs
    [pscustomobject]@{
        schema = 'ecdlp-participant/p96-precompute-plan/v1'
        utc_date = $utcDate.ToString('yyyy-MM-dd')
        cutoff_utc = $cutoff.ToString('o')
        daily_status = $jobs.P96.status
        daily_lock_held = [bool]$jobs.P96.process_lock_held
        serial_bn96 = $serialBn96
        bn96_status = if ($jobs.BN96) { $jobs.BN96.status } else { $null }
        bn96_lock_held = if ($jobs.BN96) { [bool]$jobs.BN96.process_lock_held } else { $null }
        p96_done = Test-DailyJobDone $jobs.P96
        bn96_done = if ($jobs.BN96) { Test-DailyJobDone $jobs.BN96 } else { $null }
        gpu_free_mib = Get-GpuFreeMiB
        cache = $TableCache
        cache_exists = $cacheExists
        max_build_seconds = $MaxBuildSeconds
        min_build_seconds = $MinBuildSeconds
        p96_special = -not [bool]$GenericArithmetic
    } | ConvertTo-Json -Compress
    return
}
if (-not (Test-Path -LiteralPath $cacheDir)) {
    New-Item -ItemType Directory -Path $cacheDir -Force | Out-Null
}
$schedulerLog = Join-Path $cacheDir ('ecdlp-96-scheduler-' + $utcDate.ToString('yyyy-MM-dd') + '.log')
function Write-Scheduler([string]$message) {
    Add-Content -LiteralPath $schedulerLog -Encoding utf8 `
        -Value ('{0:o} {1}' -f [datetime]::UtcNow, $message)
}
$lockPath = "$TableCache.scheduler.lock"
$lock = [IO.File]::Open($lockPath, [IO.FileMode]::OpenOrCreate,
    [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
try {
    if ($serialBn96) {
        Write-Scheduler 'Waiting for the signed ECDLP-96 and BN-96 jobs to finish'
    } else {
        Write-Scheduler 'Waiting for the signed ECDLP-96 job to finish'
    }
    $lastReport = [datetime]::UtcNow
    while ($true) {
        $now = [datetime]::UtcNow
        if ($now.Date -ne $utcDate -or $now.AddSeconds($MinBuildSeconds + 600) -ge $cutoff) {
            Write-Scheduler 'No safe build window remains'
            Write-Output 'No safe ECDLP-96 table-build window remains today'
            return
        }
        $jobs = Get-DailyLongJobs
        $p96 = $jobs.P96
        $bn96 = $jobs.BN96
        $free = 0
        $p96Done = Test-DailyJobDone $p96
        $bn96Done = -not $serialBn96 -or (Test-DailyJobDone $bn96)
        if ($p96Done -and $bn96Done) {
            $free = Get-GpuFreeMiB
            if ($free -ge $MinFreeGpuMiB) { break }
        }
        if (($now - $lastReport).TotalMinutes -ge 10) {
            Write-Scheduler "Waiting: p96=$($p96.status), p96_lock=$($p96.process_lock_held), bn96=$($bn96.status), bn96_lock=$($bn96.process_lock_held), serial_bn96=$serialBn96, gpu_free_mib=$free"
            $lastReport = $now
        }
        Start-Sleep -Seconds 30
    }
    $drive = [IO.Path]::GetPathRoot($TableCache)
    $freeDisk = ([IO.DriveInfo]::new($drive)).AvailableFreeSpace
    if ($freeDisk -lt 80GB) { throw 'Table cache volume needs at least 80 GiB free' }
    # Leave ten minutes for the final 16 GiB checksummed snapshot and another
    # 25 minutes before the 23:55 UTC record sprint begins.
    $remaining = [int][Math]::Floor(($cutoff - [datetime]::UtcNow).TotalSeconds) - 600
    $budget = [Math]::Min($MaxBuildSeconds, $remaining)
    if ($budget -lt $MinBuildSeconds) { return }
    Write-Scheduler "Starting public-table build: budget_seconds=$budget gpu_free_mib=$free"
    $env:Path = "$NvrtcBin;$env:Path"
    if ($GenericArithmetic) {
        Remove-Item Env:ECDLP_CUDA_P96_SPECIAL -ErrorAction SilentlyContinue
    } else {
        $env:ECDLP_CUDA_P96_SPECIAL = '1'
    }
    $logBase = Join-Path $cacheDir ('ecdlp-96-build-' + $utcDate.ToString('yyyy-MM-dd'))
    $stdout = "$logBase.stdout.log"
    $stderr = "$logBase.stderr.log"
    $args = @('cuda-prepare-table', '--curve', 'ecdlp-96', '--table-cache',
        ('"' + $TableCache + '"'), '--table-bits', '29', '--dp-bits', '20',
        '--gpu-threads', '32768', '--build-seconds', [string]$budget)
    $process = Start-Process -FilePath $Binary -ArgumentList $args `
        -WorkingDirectory $cacheDir -RedirectStandardOutput $stdout `
        -RedirectStandardError $stderr -WindowStyle Hidden -PassThru
    $hardStop = $cutoff.AddMinutes(15)
    while (-not $process.WaitForExit(30000)) {
        if ([datetime]::UtcNow -ge $hardStop) {
            # Only this process is stopped. The two alternating checksummed
            # snapshots leave the previous complete generation recoverable.
            $process.Kill()
            $process.WaitForExit()
            throw 'Public-table build exceeded the sprint safety cutoff'
        }
    }
    $process.Refresh()
    $exitCode = $process.ExitCode
    if ($exitCode -eq 0 -and (Test-Path -LiteralPath $TableCache)) {
        Write-Scheduler 'Verified complete public table'
        Write-Output "Verified complete ECDLP-96 public table: $TableCache"
        return
    }
    $tail = (Get-Content -LiteralPath $stderr -Tail 30) -join "`n"
    $saved = [regex]::Match($tail, 'Saved partial public generator table: (\d+)/(\d+) endpoints')
    # PowerShell 5.1 can leave ExitCode unset on an asynchronously waited
    # Start-Process handle. The native terminal message and saved snapshot are
    # stronger evidence of the expected budget exit than that nullable value.
    if ($saved.Success -and
        $tail.TrimEnd().EndsWith('Error: public preprocessing reached its build budget; no complete table was promoted') -and
        ((Test-Path -LiteralPath "$TableCache.building-0.state") -or
         (Test-Path -LiteralPath "$TableCache.building-1.state"))) {
        Write-Scheduler "Saved partial public table: $($saved.Groups[1].Value)/$($saved.Groups[2].Value) endpoints"
        Write-Output "Saved ECDLP-96 public-table progress: $($saved.Groups[1].Value) endpoints"
        return
    }
    throw "ECDLP-96 public-table build exited $exitCode; see $stderr"
} catch {
    Write-Scheduler "Error: $_"
    throw
} finally {
    $lock.Dispose()
}
