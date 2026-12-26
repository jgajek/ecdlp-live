# Replace the bounded daily P96 table opportunity with a dedicated UTC-day
# campaign only after the signed daily runner has switched to short curves.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$WorkerScript,
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$DailyConfig,
    [Parameter(Mandatory = $true)][string]$TableCache,
    [Parameter(Mandatory = $true)][string]$NvrtcBin,
    [Parameter(Mandatory = $true)][string]$BackupDirectory,
    [string]$GuardTaskNamesCsv = 'ecdlp-live-record-sprint-recurring,ecdlp-live-char3-qpa-sprint',
    [string]$TaskName = 'ecdlp-live-p96-public-precompute',
    [string]$DailyTaskName = 'ecdlp-live-daily-workstation',
    [switch]$AutoTuneBlockInverse,
    [switch]$PlanOnly
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if ((Get-TimeZone).Id -ne 'Eastern Standard Time') {
    throw 'The two local triggers require the workstation Eastern time zone'
}
$WorkerScript = (Resolve-Path -LiteralPath $WorkerScript).Path
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$DailyConfig = (Resolve-Path -LiteralPath $DailyConfig).Path
$NvrtcBin = (Resolve-Path -LiteralPath $NvrtcBin).Path
$TableCache = [IO.Path]::GetFullPath($TableCache)
$BackupDirectory = [IO.Path]::GetFullPath($BackupDirectory)
if (-not $GuardTaskNamesCsv -or $GuardTaskNamesCsv.Contains('"')) {
    throw 'Supply the exact comma-separated campaign guard task names'
}
function Quote([string]$value) {
    if ($value.Contains('"')) { throw 'Paths with double quotes are unsupported' }
    return '"' + $value + '"'
}
function Get-QuotedActionPath([string]$arguments, [string]$key) {
    if ($arguments -notmatch ('(?i)(?:^|\s)-' + [regex]::Escape($key) + '\s+"([^"]+)"')) {
        return $null
    }
    return [IO.Path]::GetFullPath($Matches[1])
}
$execute = Join-Path $PSHOME 'powershell.exe'
$arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden' +
    ' -File ' + (Quote $WorkerScript) + ' -Binary ' + (Quote $Binary) +
    ' -DailyConfig ' + (Quote $DailyConfig) +
    ' -TableCache ' + (Quote $TableCache) +
    ' -NvrtcBin ' + (Quote $NvrtcBin) +
    ' -CampaignMode -GuardTaskNamesCsv ' + (Quote $GuardTaskNamesCsv) +
    ' -ScheduledCampaignTrigger'
if ($AutoTuneBlockInverse) { $arguments += ' -AutoTuneBlockInverse' }
$workerArgs = @{
    Binary = $Binary
    DailyConfig = $DailyConfig
    TableCache = $TableCache
    NvrtcBin = $NvrtcBin
    CampaignMode = $true
    GuardTaskNamesCsv = $GuardTaskNamesCsv
    PlanOnly = $true
}
if ($AutoTuneBlockInverse) { $workerArgs.AutoTuneBlockInverse = $true }
function Get-WorkerPlan {
    $plan = & $WorkerScript @workerArgs | ConvertFrom-Json
    if ($plan.schema -ne 'ecdlp-participant/p96-precompute-plan/v1' -or
        -not $plan.campaign_mode -or
        [bool]$plan.autotune_block_inverse -ne [bool]$AutoTuneBlockInverse -or
        @($plan.campaign_jobs).Count -eq 0 -or
        @($plan.campaign_guards).Count -ne $GuardTaskNamesCsv.Split(',').Count) {
        throw 'Worker did not return the requested campaign plan'
    }
    return $plan
}
$workerPlan = Get-WorkerPlan
function Get-Readiness {
    $task = Get-ScheduledTask -TaskName $TaskName -ErrorAction Stop
    $dailyTask = Get-ScheduledTask -TaskName $DailyTaskName -ErrorAction Stop
    $reasons = @()
    if (@($task.Actions).Count -ne 1 -or
        $task.Actions[0].Execute -ne $execute -or
        $task.Principal.UserId -ne 'SYSTEM') {
        $reasons += 'Existing precomputation task action or principal differs'
    }
    if ($task.State -ne 'Ready') { $reasons += "Precomputation task is $($task.State)" }
    if (@($dailyTask.Actions).Count -ne 1 -or
        -not [string]::Equals((Get-QuotedActionPath $dailyTask.Actions[0].Arguments 'Config'),
            $DailyConfig, [StringComparison]::OrdinalIgnoreCase) -or
        -not [string]::Equals((Get-QuotedActionPath $dailyTask.Actions[0].Arguments 'Binary'),
            $Binary, [StringComparison]::OrdinalIgnoreCase)) {
        $reasons += 'Daily task action does not use the campaign config and binary'
    }
    if (@($workerPlan.campaign_jobs | Where-Object { -not $_.done }).Count) {
        $reasons += 'Signed short-curve jobs remain unfinished'
    }
    if (@($workerPlan.campaign_guards | Where-Object state -ne 'Ready').Count) {
        $reasons += 'A campaign guard task is active'
    }
    # Older workers can serialize an empty PID list as {}. Treat only that
    # exact shape as empty and reject malformed plans rather than missing a PID.
    $pidPlan = $workerPlan.participant_gpu_pids
    if ($pidPlan -is [pscustomobject] -and
        @($pidPlan.PSObject.Properties).Count -eq 0) {
        $activeParticipantPids = @()
    } else {
        if ($null -eq $pidPlan -or $pidPlan -is [pscustomobject] -or
            @($pidPlan | Where-Object { $_ -isnot [int] -and $_ -isnot [long] }).Count) {
            throw 'Worker returned an invalid participant GPU PID list'
        }
        $activeParticipantPids = @($pidPlan)
    }
    if ($activeParticipantPids.Count) {
        $reasons += 'A participant GPU process is active'
    }
    [pscustomobject]@{
        task = $task
        daily_task = $dailyTask
        reasons = $reasons
    }
}
function Test-CampaignTask($task) {
    $triggerTimes = @($task.Triggers | ForEach-Object {
        [datetime]::Parse($_.StartBoundary).ToString('HH:mm')
    } | Sort-Object)
    return (@($task.Actions).Count -eq 1 -and
        $task.Actions[0].Arguments -eq $arguments -and
        $task.Actions[0].Execute -eq $execute -and
        $task.Principal.UserId -eq 'SYSTEM' -and
        @($task.Triggers).Count -eq 2 -and
        ($triggerTimes -join ',') -eq '19:10,20:10' -and
        [Xml.XmlConvert]::ToTimeSpan($task.Settings.ExecutionTimeLimit).TotalHours -eq 24 -and
        -not $task.Settings.StartWhenAvailable -and
        [string]$task.Settings.MultipleInstances -eq 'IgnoreNew')
}
$readiness = Get-Readiness
$alreadyCampaign = Test-CampaignTask $readiness.task
$plan = [pscustomobject]@{
    schema = 'ecdlp-participant/p96-campaign-activation/v1'
    task = $TaskName
    task_state = [string]$readiness.task.State
    daily_task = $DailyTaskName
    utc_date = [datetime]::UtcNow.ToString('yyyy-MM-dd')
    triggers_local = @('19:10 daily', '20:10 daily')
    already_campaign = [bool]$alreadyCampaign
    safe = ($readiness.reasons.Count -eq 0)
    reasons = @($readiness.reasons)
    worker = $workerPlan
}
if ($PlanOnly -or $alreadyCampaign) {
    $plan | ConvertTo-Json -Compress -Depth 6
    return
}
if (-not $plan.safe) { throw ($readiness.reasons -join '; ') }
$originalXml = Export-ScheduledTask -TaskName $TaskName
$originalAction = $readiness.task.Actions[0].Arguments
# Recheck the live GPU and task states at the mutation boundary.
$workerPlan = Get-WorkerPlan
$readiness = Get-Readiness
if ($readiness.reasons.Count -or
    $readiness.task.Actions[0].Arguments -ne $originalAction) {
    throw 'Campaign activation guards changed before the task update'
}
New-Item -ItemType Directory -Path $BackupDirectory -Force | Out-Null
$backup = Join-Path $BackupDirectory ($TaskName + '-before-campaign-' +
    [datetime]::UtcNow.ToString('yyyyMMddTHHmmssZ') + '.xml')
[IO.File]::WriteAllText($backup, $originalXml, [Text.UTF8Encoding]::new($false))
$action = New-ScheduledTaskAction -Execute $execute -Argument $arguments `
    -WorkingDirectory (Split-Path -Parent $WorkerScript)
$triggers = @(
    (New-ScheduledTaskTrigger -Daily -At ([datetime]::Today.AddHours(19).AddMinutes(10))),
    (New-ScheduledTaskTrigger -Daily -At ([datetime]::Today.AddHours(20).AddMinutes(10)))
)
$settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit (New-TimeSpan -Hours 24) `
    -MultipleInstances IgnoreNew
try {
    Set-ScheduledTask -TaskName $TaskName -Action $action -Trigger $triggers `
        -Settings $settings | Out-Null
    $actual = Get-ScheduledTask -TaskName $TaskName
    if (-not (Test-CampaignTask $actual)) {
        throw 'Campaign task verification failed after update'
    }
} catch {
    Register-ScheduledTask -TaskName $TaskName -Xml $originalXml -Force | Out-Null
    throw
}
$plan | Add-Member -NotePropertyName backup -NotePropertyValue $backup
$plan | ConvertTo-Json -Compress -Depth 6
