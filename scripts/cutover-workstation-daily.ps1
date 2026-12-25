# Switch a staged daily task action to its new binary only after today's jobs
# have finished. The existing supervisor may still own an older native runner.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$RunningBinary,
    [Parameter(Mandatory = $true)][string]$RunningConfig,
    [Parameter(Mandatory = $true)][ValidatePattern('^\d{4}-\d{2}-\d{2}$')][string]$ExpectedUtcDate,
    [string]$TaskName = 'ecdlp-live-daily-workstation',
    [ValidateRange(0, 600)][int]$MaxWaitSeconds = 600,
    [switch]$PlanOnly
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$RunningBinary = (Resolve-Path -LiteralPath $RunningBinary).Path
$RunningConfig = (Resolve-Path -LiteralPath $RunningConfig).Path
$Task = Get-ScheduledTask -TaskName $TaskName
$Action = $Task.Actions | Select-Object -First 1
if ($Task.Actions.Count -ne 1 -or $Action.Arguments -notmatch '(?i)(?:^|\s)-Binary\s+"([^"]+)"') {
    throw 'Daily task has no unique quoted binary action'
}
$TargetBinary = (Resolve-Path -LiteralPath $Matches[1]).Path
if ($Action.Arguments -notmatch '(?i)(?:^|\s)-Config\s+"([^"]+)"') {
    throw 'Daily task has no quoted configuration'
}
$Config = (Resolve-Path -LiteralPath $Matches[1]).Path
$RunnerPattern = '(?i)\bdaily\s+run\s+--config\s+"?' + [regex]::Escape($Config) + '"?(?:\s|$)'
$OldRunnerPattern = '(?i)\bdaily\s+run\s+--config\s+"?' + [regex]::Escape($RunningConfig) + '"?(?:\s|$)'
if ([string]::Equals($TargetBinary, $RunningBinary, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Task action already uses the supplied running binary'
}
$StopScript = Join-Path $PSScriptRoot 'stop-workstation-daily.ps1'
if (-not (Test-Path -LiteralPath $StopScript)) { throw 'Daily process-tree stop script is missing' }
$Deadline = [datetime]::SpecifyKind(
    [datetime]::ParseExact($ExpectedUtcDate, 'yyyy-MM-dd',
        [Globalization.CultureInfo]::InvariantCulture), [DateTimeKind]::Utc
).AddDays(1).AddMinutes(-10)
$LogPath = Join-Path (Split-Path -Parent $Config) 'daily-release-cutover.log'
function Write-Cutover([string]$Message) {
    Add-Content -LiteralPath $LogPath -Encoding utf8 -Value ('{0:o} {1}' -f [datetime]::UtcNow, $Message)
}
function Get-UnfinishedJobs([string]$Binary, [string]$DailyConfig) {
    $configured = @((Get-Content -LiteralPath $DailyConfig -Raw | ConvertFrom-Json).curves)
    if (-not $configured.Count -or
        @($configured | Select-Object -Unique).Count -ne $configured.Count) {
        throw "Daily config has no unique curve list: $DailyConfig"
    }
    $json = & $Binary daily status --config $DailyConfig --date $ExpectedUtcDate
    if ($LASTEXITCODE -ne 0) { throw "Daily status failed for $DailyConfig; refusing cutover" }
    $status = $json | ConvertFrom-Json
    $jobs = @($status.jobs)
    $selectedJobs = @(foreach ($curve in $configured) {
        $matches = @($jobs | Where-Object curve -eq $curve)
        if ($matches.Count -ne 1) {
            throw "Daily status has no unique $curve job for $DailyConfig"
        }
        $matches[0]
    })
    @($selectedJobs | Where-Object {
        if ($_.process_lock_held) { return $true }
        if ($_.status -eq 'submitted') { return $false }
        # A stopped search can be resumed if it has not spent its entire
        # configured budget. A saved but unsubmitted proof still needs the
        # running profile to retry publication before that curve is omitted.
        if ($_.status -eq 'stopped') {
            return [int64]$_.budget_used_ms -lt 1000 * [int64]$_.budget_seconds
        }
        return $true
    } | ForEach-Object { $_.curve + ':' + $_.status })
}
function Get-Readiness {
    $runningUnfinished = @(Get-UnfinishedJobs $RunningBinary $RunningConfig)
    $targetUnfinished = @(Get-UnfinishedJobs $TargetBinary $Config)
    $plan = (& $StopScript -TaskName $TaskName -RunningBinary $RunningBinary -RunningConfig $RunningConfig -PlanOnly) | ConvertFrom-Json
    $oldIds = @($plan.process_ids)
    $processes = @(Get-CimInstance Win32_Process)
    $activeChildren = @($processes | Where-Object {
        [string]::Equals($_.ExecutablePath, $RunningBinary, [StringComparison]::OrdinalIgnoreCase) -and
        (($_.CommandLine -match '(?i)\bsolve\b') -or
            ($oldIds -contains [int]$_.ProcessId -and
             $_.CommandLine -notmatch $OldRunnerPattern))
    })
    $newRunner = @($processes | Where-Object {
        [string]::Equals($_.ExecutablePath, $TargetBinary, [StringComparison]::OrdinalIgnoreCase) -and
        $_.CommandLine -match $RunnerPattern
    })
    [pscustomobject]@{
        schema = 'ecdlp-participant/daily-release-cutover/v1'
        utc_date = [datetime]::UtcNow.ToString('yyyy-MM-dd')
        task = $TaskName
        task_state = [string](Get-ScheduledTask -TaskName $TaskName).State
        running_binary = $RunningBinary
        running_config = $RunningConfig
        target_binary = $TargetBinary
        running_unfinished = $runningUnfinished
        target_unfinished = $targetUnfinished
        old_process_ids = $oldIds
        active_child_ids = @($activeChildren | ForEach-Object { [int]$_.ProcessId })
        new_runner_ids = @($newRunner | ForEach-Object { [int]$_.ProcessId })
        safe = ($runningUnfinished.Count -eq 0 -and $targetUnfinished.Count -eq 0 -and
            $activeChildren.Count -eq 0)
    }
}
if ($PlanOnly) {
    Get-Readiness | ConvertTo-Json -Compress
    return
}
if ([datetime]::UtcNow.ToString('yyyy-MM-dd') -ne $ExpectedUtcDate) {
    throw 'UTC date changed; refusing stale release cutover'
}
Write-Cutover "Waiting for terminal daily jobs; target=$TargetBinary"
$EndWait = [datetime]::UtcNow.AddSeconds($MaxWaitSeconds)
do {
    if ([datetime]::UtcNow -ge $Deadline) {
        Write-Cutover 'Cutover skipped: too close to the next signed round'
        throw 'No safe cutover window remains before midnight UTC'
    }
    $state = Get-Readiness
    if ($state.new_runner_ids.Count -gt 0) {
        Write-Cutover 'Target runner already active'
        $state | ConvertTo-Json -Compress
        return
    }
    if ($state.safe) { break }
    Start-Sleep -Seconds 15
} while ([datetime]::UtcNow -lt $EndWait)
if (-not $state.safe) {
    Write-Cutover "Cutover skipped: running_unfinished=$($state.running_unfinished -join ',') target_unfinished=$($state.target_unfinished -join ',') active_children=$($state.active_child_ids -join ',')"
    throw 'Daily jobs or solver children remain active; old runner was left intact'
}
# Another administrator may have changed the scheduled action while we waited.
$currentAction = (Get-ScheduledTask -TaskName $TaskName).Actions | Select-Object -First 1
if ($currentAction.Arguments -notmatch '(?i)(?:^|\s)-Binary\s+"([^"]+)"' -or
    -not [string]::Equals([IO.Path]::GetFullPath($Matches[1]), $TargetBinary,
        [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Daily task action changed while waiting; refusing cutover'
}
# All configured jobs are terminal, and the old tree has no native solver
# children. The stop helper rechecks each PID's identity before killing it.
Write-Cutover "Stopping old runner; process_ids=$($state.old_process_ids -join ',')"
& $StopScript -TaskName $TaskName -RunningBinary $RunningBinary -RunningConfig $RunningConfig | Out-Null
$stopDeadline = [datetime]::UtcNow.AddSeconds(30)
do {
    $old = @(Get-CimInstance Win32_Process | Where-Object {
        [string]::Equals($_.ExecutablePath, $RunningBinary, [StringComparison]::OrdinalIgnoreCase) -and
        $_.CommandLine -match $OldRunnerPattern
    })
    $taskStopped = (Get-ScheduledTask -TaskName $TaskName).State -ne 'Running'
    if ($old.Count -eq 0 -and $taskStopped) { break }
    Start-Sleep -Seconds 1
} while ([datetime]::UtcNow -lt $stopDeadline)
if ($old.Count -ne 0 -or -not $taskStopped) {
    throw 'Old runner or supervisor survived task stop; refusing overlapping start'
}
Start-ScheduledTask -TaskName $TaskName
$startDeadline = [datetime]::UtcNow.AddSeconds(60)
do {
    $state = Get-Readiness
    if ($state.new_runner_ids.Count -gt 0) {
        Write-Cutover "Target runner active; process_ids=$($state.new_runner_ids -join ',')"
        $state | ConvertTo-Json -Compress
        return
    }
    Start-Sleep -Seconds 2
} while ([datetime]::UtcNow -lt $startDeadline)
throw 'Task started but the target daily runner did not appear'
