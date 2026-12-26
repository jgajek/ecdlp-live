# Install the daily signed P96 handoff after validating the exact worker plan.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$WorkerScript,
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$TemplateConfig,
    [Parameter(Mandatory = $true)][string]$TableCache,
    [Parameter(Mandatory = $true)][string]$NvrtcBin,
    [Parameter(Mandatory = $true)][string]$Root,
    [string]$TaskName = 'ecdlp-live-p96-postbuild',
    [switch]$StartNow,
    [switch]$PlanOnly
)
$ErrorActionPreference = 'Stop'
$WorkerScript = (Resolve-Path -LiteralPath $WorkerScript).Path
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$TemplateConfig = (Resolve-Path -LiteralPath $TemplateConfig).Path
$NvrtcBin = (Resolve-Path -LiteralPath $NvrtcBin).Path
$TableCache = [IO.Path]::GetFullPath($TableCache)
$Root = [IO.Path]::GetFullPath($Root)
if ((Get-TimeZone).Id -ne 'Eastern Standard Time') {
    throw 'The workstation task requires its configured Eastern time zone'
}
function Quote([string]$value) {
    if ($value.Contains('"')) { throw 'Double quotes in paths are unsupported' }
    return '"' + $value + '"'
}
$arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden' +
    ' -File ' + (Quote $WorkerScript) + ' -Binary ' + (Quote $Binary) +
    ' -TemplateConfig ' + (Quote $TemplateConfig) +
    ' -TableCache ' + (Quote $TableCache) +
    ' -NvrtcBin ' + (Quote $NvrtcBin) + ' -Root ' + (Quote $Root)
$execute = Join-Path $PSHOME 'powershell.exe'
function Test-Task($task) {
    if (-not $task -or @($task.Actions).Count -ne 1 -or
        $task.Actions[0].Execute -ne $execute -or
        $task.Actions[0].Arguments -ne $arguments -or
        $task.Principal.UserId -ne 'SYSTEM' -or
        @($task.Triggers).Count -ne 1 -or
        [datetime]::Parse($task.Triggers[0].StartBoundary).ToString('HH:mm') -ne '01:00' -or
        -not $task.Settings.StartWhenAvailable -or
        [string]$task.Settings.MultipleInstances -ne 'IgnoreNew' -or
        [Xml.XmlConvert]::ToTimeSpan($task.Settings.ExecutionTimeLimit).TotalHours -ne 24) {
        return $false
    }
    return $true
}
$workerPlan = & $WorkerScript -Binary $Binary -TemplateConfig $TemplateConfig `
    -TableCache $TableCache -NvrtcBin $NvrtcBin -Root $Root -PlanOnly |
    ConvertFrom-Json
if ($workerPlan.schema -ne 'ecdlp-participant/p96-postbuild-plan/v1' -or
    $workerPlan.table_cache -ne $TableCache) {
    throw 'Worker did not validate the requested public table'
}
$existing = Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
$alreadyInstalled = $false
if ($existing) {
    $alreadyInstalled = Test-Task $existing
    if (-not $alreadyInstalled) {
        throw 'Existing scheduled task has a different action, trigger or settings'
    }
}
$plan = [pscustomobject]@{
    schema = 'ecdlp-participant/p96-postbuild-install/v1'
    task = $TaskName
    already_installed = [bool]$alreadyInstalled
    start_now = [bool]$StartNow
    trigger_local = '01:00 daily'
    worker = $workerPlan
}
if ($PlanOnly) {
    $plan | ConvertTo-Json -Compress -Depth 5
    return
}
if (-not $existing) {
    $action = New-ScheduledTaskAction -Execute $execute -Argument $arguments `
        -WorkingDirectory (Split-Path -Parent $WorkerScript)
    $trigger = New-ScheduledTaskTrigger -Daily -At ([datetime]::Today.AddHours(1))
    $settings = New-ScheduledTaskSettingsSet -StartWhenAvailable `
        -ExecutionTimeLimit (New-TimeSpan -Hours 24) -MultipleInstances IgnoreNew
    Register-ScheduledTask -TaskName $TaskName -Action $action -Trigger $trigger `
        -Settings $settings -User 'SYSTEM' -RunLevel Highest | Out-Null
}
$actual = Get-ScheduledTask -TaskName $TaskName
if (-not (Test-Task $actual)) {
    throw 'Installed task failed action, trigger or settings verification'
}
if ($StartNow) {
    if (-not $workerPlan.ready -and
        @($workerPlan.builder_pids).Count -eq 0) {
        throw 'No complete public table or live builder; refusing to start watcher'
    }
    Start-ScheduledTask -TaskName $TaskName
    Start-Sleep -Seconds 3
    $actual = Get-ScheduledTask -TaskName $TaskName
    if ($actual.State -ne 'Running') {
        $info = Get-ScheduledTaskInfo -TaskName $TaskName
        throw "P96 post-build task exited immediately: $($info.LastTaskResult)"
    }
}
$plan | Add-Member -NotePropertyName installed_state -NotePropertyValue ([string]$actual.State)
$plan | ConvertTo-Json -Compress -Depth 5
