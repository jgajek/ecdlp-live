# Replace only the ready Char3 sprint task's action after a signed rehearsal.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$WorkerScript,
    [Parameter(Mandatory = $true)][string]$PreviousWorkerScript,
    [Parameter(Mandatory = $true)][string]$Config,
    [Parameter(Mandatory = $true)][string]$BackupDirectory,
    [string]$TaskName = 'ecdlp-live-char3-qpa-sprint',
    [switch]$PlanOnly
)
$ErrorActionPreference = 'Stop'
$WorkerScript = (Resolve-Path -LiteralPath $WorkerScript).Path
$PreviousWorkerScript = (Resolve-Path -LiteralPath $PreviousWorkerScript).Path
$Config = (Resolve-Path -LiteralPath $Config).Path
$BackupDirectory = [IO.Path]::GetFullPath($BackupDirectory)
foreach ($path in @($WorkerScript, $PreviousWorkerScript, $Config, $BackupDirectory)) {
    if ($path.Contains('"')) { throw 'Paths with double quotes are unsupported' }
}
$settings = Get-Content -LiteralPath $Config -Raw | ConvertFrom-Json
if ($settings.schema -ne 'ecdlp-live/workstation-char3-sprint/v1' -or
    $settings.task_name -ne $TaskName -or
    [int]$settings.tables.'char3-97'.threads -ne 16 -or
    [int]$settings.tables.'char3-163'.threads -ne 16) {
    throw 'The staged config is not the tested 16+16-thread Char3 profile'
}
$prefix = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File '
$previousArgs = $prefix + '"' + $PreviousWorkerScript + '" -Config "' + $Config + '"'
$nextArgs = $prefix + '"' + $WorkerScript + '" -Config "' + $Config + '" -Parallel'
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
        schema = 'ecdlp-participant/char3-parallel-activation/v1'
        task = $TaskName
        state = [string]$task.State
        already_parallel = [bool]$already
        safe = ($reasons.Count -eq 0)
        reasons = @($reasons)
    }
}
$task = Read-Task
$plan = Get-Plan $task
if ($PlanOnly -or $plan.already_parallel) {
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
$backup = Join-Path $BackupDirectory ($TaskName + '-before-parallel-' +
    [datetime]::UtcNow.ToString('yyyyMMddTHHmmssZ') + '.xml')
[IO.File]::WriteAllText($backup, $originalXml, [Text.UTF8Encoding]::new($false))
$action = New-ScheduledTaskAction -Execute $task.Actions[0].Execute `
    -Argument $nextArgs -WorkingDirectory $task.Actions[0].WorkingDirectory
try {
    Set-ScheduledTask -TaskName $TaskName -Action $action | Out-Null
    $verified = Get-Plan (Read-Task)
    if (-not $verified.safe -or -not $verified.already_parallel) {
        throw 'Char3 parallel task verification failed'
    }
} catch {
    Register-ScheduledTask -TaskName $TaskName -Xml $originalXml -Force | Out-Null
    throw
}
$plan | Add-Member -NotePropertyName backup -NotePropertyValue $backup
$plan | ConvertTo-Json -Compress
