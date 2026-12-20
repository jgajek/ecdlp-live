# Run daily on the workstation to ensure the next SS-128 UTC round has a
# one-time certified-log preloader. The native daily runner remains the
# fallback and owns proof submission and crash recovery.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Script,
    [Parameter(Mandatory = $true)][string]$Installer,
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$Config,
    [ValidateRange(5, 60)][int]$LeadMinutes = 15,
    [long]$AffinityMask = 0,
    [switch]$PlanOnly,
    [switch]$Install
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if ($PlanOnly -and $Install) { throw 'Choose PlanOnly or Install' }
if ($AffinityMask -lt 0) { throw 'AffinityMask must be nonnegative' }
$Script = (Resolve-Path -LiteralPath $Script).Path
$Installer = (Resolve-Path -LiteralPath $Installer).Path
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$Config = (Resolve-Path -LiteralPath $Config).Path
$now = [datetime]::UtcNow
$midnight = $now.Date.AddDays(1)
if ($midnight.AddMinutes(-$LeadMinutes) -le $now.AddMinutes(2)) {
    $midnight = $midnight.AddDays(1)
}
$date = $midnight.ToString('yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture)
$plan = & $Installer -Script $Script -Binary $Binary -Config $Config -Date $date `
    -LeadMinutes $LeadMinutes -AffinityMask $AffinityMask -PlanOnly | ConvertFrom-Json
if ($plan.task -ne "ecdlp-live-ss128-preload-$date" -or $plan.round -le 0) {
    throw 'Preload installer returned an invalid next-round plan'
}
$existing = Get-ScheduledTask -TaskName $plan.task -ErrorAction SilentlyContinue
if ($existing) {
    if (@($existing.Actions).Count -ne 1 -or @($existing.Triggers).Count -ne 1 -or
        $existing.Principal.UserId -ne 'SYSTEM' -or $existing.State -ne 'Ready' -or
        $existing.Actions[0].Execute -ne (Join-Path $PSHOME 'powershell.exe')) {
        throw "Existing preload task has unexpected action, trigger or account: $($plan.task)"
    }
    $action = $existing.Actions[0]
    $arguments = [string]$action.Arguments
    foreach ($part in @("-File `"$Script`"", "-Binary `"$Binary`"", "-Config `"$Config`"", "-Date $date")) {
        if (-not $arguments.Contains($part)) {
            throw "Existing preload task does not match the current plan: $part"
        }
    }
    if ($AffinityMask -ne 0 -and -not $arguments.Contains("-AffinityMask $AffinityMask")) {
        throw 'Existing preload task has a different CPU affinity'
    }
    $actual = [datetime]::Parse($existing.Triggers[0].StartBoundary)
    $expected = [datetime]::Parse($plan.start_local)
    if ($actual.ToString('s') -ne $expected.ToString('s')) {
        throw "Existing preload task starts at the wrong local time: $($plan.task)"
    }
}
if ($PlanOnly) {
    [pscustomobject]@{ plan = $plan; task_exists = [bool]$existing } | ConvertTo-Json -Depth 4 -Compress
    return
}
if ($Install) {
    # The daily local-noon trigger only schedules the next one-time task. Its
    # actual start is computed from UTC each day, so DST never shifts the round.
    $taskName = 'ecdlp-live-ss128-auto-preload'
    function Quote([string]$value) {
        if ($value.Contains('"')) { throw 'Paths with double quotes are unsupported' }
        return '"' + $value + '"'
    }
    $arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden' +
        ' -File ' + (Quote $PSCommandPath) + ' -Script ' + (Quote $Script) +
        ' -Installer ' + (Quote $Installer) + ' -Binary ' + (Quote $Binary) +
        ' -Config ' + (Quote $Config) + ' -LeadMinutes ' + $LeadMinutes
    if ($AffinityMask -ne 0) { $arguments += ' -AffinityMask ' + $AffinityMask }
    $action = New-ScheduledTaskAction -Execute (Join-Path $PSHOME 'powershell.exe') `
        -Argument $arguments -WorkingDirectory (Split-Path -Parent $Config)
    $trigger = New-ScheduledTaskTrigger -Daily -At ([datetime]::Today.AddHours(12))
    $principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
    $settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit (New-TimeSpan -Minutes 15) `
        -RestartCount 2 -RestartInterval (New-TimeSpan -Minutes 1) -StartWhenAvailable
    Register-ScheduledTask -TaskName $taskName -Action $action -Trigger $trigger `
        -Principal $principal -Settings $settings `
        -Description 'Ensure the next UTC SS-128 certified-log preload is scheduled' -Force | Out-Null
    $registered = Get-ScheduledTask -TaskName $taskName
    if (@($registered.Actions).Count -ne 1 -or @($registered.Triggers).Count -ne 1 -or
        $registered.Principal.UserId -ne 'SYSTEM' -or
        -not ([string]$registered.Actions[0].Arguments).Contains("-File `"$PSCommandPath`"")) {
        throw 'Could not verify recurring SS-128 preload controller'
    }
}
if (-not $existing) {
    $created = & $Installer -Script $Script -Binary $Binary -Config $Config -Date $date `
        -LeadMinutes $LeadMinutes -AffinityMask $AffinityMask | ConvertFrom-Json
    if ($created.task -ne $plan.task -or $created.round -ne $plan.round) {
        throw 'Registered SS-128 preload differs from the validated plan'
    }
}
[pscustomobject]@{
    schema = 'ecdlp-participant/ss128-auto-preload/v1'
    date = $date
    round = $plan.round
    preload_start_utc = $plan.start_utc
    task = $plan.task
    action = if ($existing) { 'verified-existing' } else { 'registered' }
    recurring_controller = [bool]$Install
} | ConvertTo-Json -Compress
