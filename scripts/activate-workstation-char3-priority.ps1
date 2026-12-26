# Replace only the ready Char3 sprint task's action after both signed rehearsals.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$WorkerScript,
    [Parameter(Mandatory = $true)][string]$PreviousWorkerScript,
    [Parameter(Mandatory = $true)][string]$Config,
    [Parameter(Mandatory = $true)][string]$PreviousConfig,
    [Parameter(Mandatory = $true)][string]$RehearsalDirectory,
    [Parameter(Mandatory = $true)][string]$BackupDirectory,
    [string]$TaskName = 'ecdlp-live-char3-qpa-sprint',
    [switch]$PlanOnly
)
$ErrorActionPreference = 'Stop'
$WorkerScript = (Resolve-Path -LiteralPath $WorkerScript).Path
$PreviousWorkerScript = (Resolve-Path -LiteralPath $PreviousWorkerScript).Path
$Config = (Resolve-Path -LiteralPath $Config).Path
$PreviousConfig = (Resolve-Path -LiteralPath $PreviousConfig).Path
$RehearsalDirectory = (Resolve-Path -LiteralPath $RehearsalDirectory).Path
$BackupDirectory = [IO.Path]::GetFullPath($BackupDirectory)
foreach ($path in @($WorkerScript, $PreviousWorkerScript, $Config, $PreviousConfig, $BackupDirectory)) {
    if ($path.Contains('"')) { throw 'Paths with double quotes are unsupported' }
}
$settings = Get-Content -LiteralPath $Config -Raw | ConvertFrom-Json
if ($settings.schema -ne 'ecdlp-live/workstation-char3-sprint/v1' -or
    $settings.task_name -ne $TaskName -or
    [int]$settings.tables.'char3-97'.threads -ne 16 -or
    [int]$settings.tables.'char3-163'.threads -ne 32) {
    throw 'The staged config is not the tested 16/32-thread Char3 profile'
}
$old = Get-Content -LiteralPath $PreviousConfig -Raw | ConvertFrom-Json
if ($old.schema -ne $settings.schema -or $old.task_name -ne $TaskName -or
    [int]$old.tables.'char3-97'.threads -ne 16 -or
    [int]$old.tables.'char3-163'.threads -ne 16) {
    throw 'The previous config is not the expected 16+16 profile'
}
foreach ($curve in @('char3-97', 'char3-163')) {
    foreach ($field in @('path', 'sha256', 'glog_sha256')) {
        if ($settings.tables.$curve.$field -ne $old.tables.$curve.$field) {
            throw "$curve pinned public table changed"
        }
    }
}
if ($settings.binary -ne $old.binary -or $settings.binary_sha256 -ne $old.binary_sha256 -or
    $settings.version -ne $old.version -or $settings.daily_config -ne $old.daily_config) {
    throw 'Pinned binary or daily configuration changed'
}
$Binary = (Resolve-Path -LiteralPath $settings.binary).Path
if ((Get-FileHash -LiteralPath $Binary -Algorithm SHA256).Hash -ne $settings.binary_sha256) {
    throw 'Pinned binary hash mismatch'
}
$Proofs = Get-ChildItem -LiteralPath $RehearsalDirectory -Filter 'char3-*.json' -File
if ($Proofs.Count -ne 2) { throw 'Require exactly two rehearsal proofs' }
$ReferenceBeacon = $null
foreach ($curve in @('char3-163', 'char3-97')) {
    $Path = @($Proofs | Where-Object Name -Like "$curve-*.json")
    if ($Path.Count -ne 1) { throw "Require one rehearsal proof for $curve" }
    $Proof = Get-Content -LiteralPath $Path[0].FullName -Raw | ConvertFrom-Json
    if ($Proof.curve_id -ne $curve -or [int]$Proof.threads -ne [int]$settings.tables.$curve.threads -or
        $Proof.engine_revision -notmatch '\+char3-qpa-gevermann-' -or
        [int64]$Proof.beacon.round -le 0) { throw "$curve rehearsal proof identity mismatch" }
    if ($null -eq $ReferenceBeacon) { $ReferenceBeacon = [int64]$Proof.beacon.round }
    elseif ([int64]$Proof.beacon.round -ne $ReferenceBeacon) { throw 'Rehearsal rounds differ' }
    & $Binary verify $Path[0].FullName *> $null
    if ($LASTEXITCODE -ne 0) { throw "$curve rehearsal proof failed native verification" }
}
$prefix = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File '
$previousArgs = $prefix + '"' + $PreviousWorkerScript + '" -Config "' + $PreviousConfig + '" -Parallel'
$nextArgs = $prefix + '"' + $WorkerScript + '" -Config "' + $Config + '" -Prioritize163'
function Read-Task {
    $task = Get-ScheduledTask -TaskName $TaskName -ErrorAction Stop
    if (@($task.Actions).Count -ne 1) { throw 'Char3 task has no unique action' }
    return $task
}
function Get-Plan($task) {
    $already = $task.Actions[0].Arguments -eq $nextArgs
    $reasons = @()
    if ($task.State -ne 'Ready') { $reasons += "Char3 task is $($task.State)" }
    if ($task.Principal.UserId -ne 'SYSTEM') { $reasons += 'Char3 task is not SYSTEM-owned' }
    if ($task.Actions[0].Arguments -ne $previousArgs -and -not $already) {
        $reasons += 'Char3 task action differs from the expected previous worker'
    }
    [pscustomobject]@{
        schema = 'ecdlp-participant/char3-priority-activation/v1'
        task = $TaskName
        state = [string]$task.State
        already_prioritized = [bool]$already
        safe = ($reasons.Count -eq 0)
        reasons = @($reasons)
    }
}
$task = Read-Task
$plan = Get-Plan $task
if ($PlanOnly -or $plan.already_prioritized) {
    $plan | ConvertTo-Json -Compress
    return
}
if (-not $plan.safe) { throw ($plan.reasons -join '; ') }
$originalXml = Export-ScheduledTask -TaskName $TaskName
$task = Read-Task
if (-not (Get-Plan $task).safe -or $task.Actions[0].Arguments -ne $previousArgs) {
    throw 'Char3 task changed before activation'
}
New-Item -ItemType Directory -Path $BackupDirectory -Force | Out-Null
$backup = Join-Path $BackupDirectory ($TaskName + '-before-priority-' +
    [datetime]::UtcNow.ToString('yyyyMMddTHHmmssZ') + '.xml')
[IO.File]::WriteAllText($backup, $originalXml, [Text.UTF8Encoding]::new($false))
$action = New-ScheduledTaskAction -Execute $task.Actions[0].Execute `
    -Argument $nextArgs -WorkingDirectory $task.Actions[0].WorkingDirectory
try {
    Set-ScheduledTask -TaskName $TaskName -Action $action | Out-Null
    $verified = Get-Plan (Read-Task)
    if (-not $verified.safe -or -not $verified.already_prioritized) {
        throw 'Char3 priority task verification failed'
    }
} catch {
    Register-ScheduledTask -TaskName $TaskName -Xml $originalXml -Force | Out-Null
    throw
}
$plan | Add-Member -NotePropertyName backup -NotePropertyValue $backup
$plan | ConvertTo-Json -Compress
