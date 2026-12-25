# Register one bounded ECDLP-96 public-table build opportunity each local day.
# The worker chooses its actual start and stop from the current UTC round.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Script,
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$DailyConfig,
    [Parameter(Mandatory = $true)][string]$TableCache,
    [Parameter(Mandatory = $true)][string]$NvrtcBin,
    [string]$SerialBn96FromUtcDate,
    [switch]$AutoTuneBlockInverse,
    [switch]$PlanOnly
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Script = (Resolve-Path -LiteralPath $Script).Path
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$DailyConfig = (Resolve-Path -LiteralPath $DailyConfig).Path
$NvrtcBin = (Resolve-Path -LiteralPath $NvrtcBin).Path
$TableCache = [IO.Path]::GetFullPath($TableCache)
function Quote([string]$value) {
    if ($value.Contains('"')) { throw 'Paths with double quotes are unsupported' }
    return '"' + $value + '"'
}
$taskName = 'ecdlp-live-p96-public-precompute'
$arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden' +
    ' -File ' + (Quote $Script) + ' -Binary ' + (Quote $Binary) +
    ' -DailyConfig ' + (Quote $DailyConfig) +
    ' -TableCache ' + (Quote $TableCache) +
    ' -NvrtcBin ' + (Quote $NvrtcBin)
if ($SerialBn96FromUtcDate) {
    [void][datetime]::ParseExact($SerialBn96FromUtcDate, 'yyyy-MM-dd',
        [Globalization.CultureInfo]::InvariantCulture)
    $arguments += ' -SerialBn96FromUtcDate ' + (Quote $SerialBn96FromUtcDate)
}
if ($AutoTuneBlockInverse) { $arguments += ' -AutoTuneBlockInverse' }
$execute = Join-Path $PSHOME 'powershell.exe'
$existing = Get-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue
if ($existing -and (@($existing.Actions).Count -ne 1 -or
    @($existing.Triggers).Count -ne 1 -or
    $existing.Actions[0].Execute -ne $execute -or
    $existing.Actions[0].Arguments -ne $arguments -or
    $existing.Principal.UserId -ne 'SYSTEM' -or
    $existing.Triggers[0].DaysInterval -ne 1 -or
    [datetime]::Parse($existing.Triggers[0].StartBoundary).ToString('HH:mm') -ne '11:30' -or
    $existing.Settings.ExecutionTimeLimit -ne 'PT18H')) {
    throw 'Existing ECDLP-96 precomputation task differs from this plan'
}
$workerArgs = @{
    Binary = $Binary
    DailyConfig = $DailyConfig
    TableCache = $TableCache
    NvrtcBin = $NvrtcBin
    PlanOnly = $true
}
if ($SerialBn96FromUtcDate) { $workerArgs.SerialBn96FromUtcDate = $SerialBn96FromUtcDate }
if ($AutoTuneBlockInverse) { $workerArgs.AutoTuneBlockInverse = $true }
$workerPlan = & $Script @workerArgs | ConvertFrom-Json
if ($workerPlan.schema -ne 'ecdlp-participant/p96-precompute-plan/v1' -or
    [bool]$workerPlan.autotune_block_inverse -ne [bool]$AutoTuneBlockInverse) {
    throw 'Worker did not return a valid plan'
}
$plan = [pscustomobject]@{
    schema = 'ecdlp-participant/p96-precompute-task/v1'
    task = $taskName
    start_local = '11:30 daily'
    action = $(if ($existing) { 'already-registered' } elseif ($PlanOnly) { 'planned' } else { 'registered' })
    worker = $workerPlan
}
if ($PlanOnly -or $existing) { $plan | ConvertTo-Json -Compress -Depth 5; return }
$action = New-ScheduledTaskAction -Execute $execute -Argument $arguments `
    -WorkingDirectory (Split-Path -Parent $Script)
$trigger = New-ScheduledTaskTrigger -Daily -At ([datetime]::Today.AddHours(11).AddMinutes(30))
$principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
$settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit (New-TimeSpan -Hours 18) `
    -StartWhenAvailable
Register-ScheduledTask -TaskName $taskName -Action $action -Trigger $trigger `
    -Principal $principal -Settings $settings `
    -Description 'Advance the resumable ECDLP-96 public CUDA table after its daily solve' | Out-Null
$actual = Get-ScheduledTask -TaskName $taskName
if ($actual.Actions[0].Arguments -ne $arguments -or $actual.Principal.UserId -ne 'SYSTEM') {
    throw 'Registered ECDLP-96 precomputation task does not match the plan'
}
$plan | ConvertTo-Json -Compress -Depth 5
