# Register one verified SS-128 preloader before a specific UTC daily round.
# A one-time trigger is used so daylight-saving changes cannot shift UTC time.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Script,
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$Config,
    [Parameter(Mandatory = $true)][ValidatePattern('^\d{4}-\d{2}-\d{2}$')][string]$Date,
    [ValidateRange(5, 60)][int]$LeadMinutes = 15,
    [long]$AffinityMask = 0,
    [switch]$PlanOnly
)
$ErrorActionPreference = 'Stop'
if ($AffinityMask -lt 0) { throw 'AffinityMask must be nonnegative' }
$Script = (Resolve-Path -LiteralPath $Script).Path
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$Config = (Resolve-Path -LiteralPath $Config).Path
$day = [datetime]::ParseExact($Date, 'yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture)
$midnightUtc = [datetime]::SpecifyKind($day, [DateTimeKind]::Utc)
$startUtc = $midnightUtc.AddMinutes(-$LeadMinutes)
if ($startUtc -le [datetime]::UtcNow) { throw "Preload time has passed: $startUtc UTC" }
$startLocal = [TimeZoneInfo]::ConvertTimeFromUtc($startUtc, [TimeZoneInfo]::Local)
$taskName = "ecdlp-live-ss128-preload-$Date"
$preloadPlan = & $Script -Binary $Binary -Config $Config -Date $Date -AffinityMask $AffinityMask -PlanOnly | ConvertFrom-Json
if ($preloadPlan.date -ne $Date -or $preloadPlan.round -le 0 -or
    $preloadPlan.affinity_mask -ne $AffinityMask) {
    throw 'SS-128 preloader plan is invalid'
}
$plan = [pscustomobject]@{
    task = $taskName
    start_utc = $startUtc.ToString('o')
    start_local = $startLocal.ToString('o')
    round = $preloadPlan.round
    proof = $preloadPlan.proof
    binary = $Binary
    script = $Script
    log_extension = $preloadPlan.log_extension
    affinity_mask = $AffinityMask
}
if ($PlanOnly) { $plan | ConvertTo-Json -Compress; return }
if (Get-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue) {
    throw "Task already exists: $taskName"
}
function Quote([string]$value) {
    if ($value.Contains('"')) { throw 'Paths with double quotes are unsupported' }
    return '"' + $value + '"'
}
$arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden' +
    ' -File ' + (Quote $Script) + ' -Binary ' + (Quote $Binary) +
    ' -Config ' + (Quote $Config) + ' -Date ' + $Date
if ($AffinityMask -ne 0) { $arguments += ' -AffinityMask ' + $AffinityMask }
$action = New-ScheduledTaskAction -Execute (Join-Path $PSHOME 'powershell.exe') `
    -Argument $arguments -WorkingDirectory (Split-Path -Parent $Config)
$trigger = New-ScheduledTaskTrigger -Once -At $startLocal
$principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
$settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) `
    -RestartCount 2 -RestartInterval (New-TimeSpan -Minutes 1) -StartWhenAvailable
Register-ScheduledTask -TaskName $taskName -Action $action -Trigger $trigger `
    -Principal $principal -Settings $settings `
    -Description "Preload certified SS-128 logs for UTC daily round $Date" | Out-Null
$registered = Get-ScheduledTask -TaskName $taskName
if ($registered.Triggers.Count -ne 1 -or $registered.Actions.Count -ne 1) {
    throw "Could not verify registered task $taskName"
}
$plan | ConvertTo-Json -Compress
