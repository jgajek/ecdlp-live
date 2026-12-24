# Stop the workstation daily task and its native runner/solve process tree.
# Task Scheduler stops the PowerShell supervisor but can leave its children alive.
[CmdletBinding()]
param(
    [string]$TaskName = 'ecdlp-live-daily-workstation',
    # When a task action was upgraded while its old supervisor was still
    # running, select the old binary's process tree for the handoff.
    [string]$RunningBinary,
    [string]$RunningConfig,
    [switch]$PlanOnly
)
$ErrorActionPreference = 'Stop'

$Task = Get-ScheduledTask -TaskName $TaskName
$Action = $Task.Actions | Select-Object -First 1
if ($Task.Actions.Count -ne 1 -or $Action.Execute -notmatch '(?i)(?:^|\\)powershell\.exe$' -or
    $Action.Arguments -notmatch '(?i)(?:^|\s)-File\s+"[^"]*workstation-daily\.ps1"' -or
    $Action.Arguments -notmatch '(?i)(?:^|\s)-Binary\s+"([^"]+)"') {
    throw "Task $TaskName is not a workstation daily supervisor with one quoted binary"
}
$Binary = [IO.Path]::GetFullPath($Matches[1])
$RunningBinary = if ($RunningBinary) { [IO.Path]::GetFullPath($RunningBinary) } else { $Binary }
if ($Action.Arguments -notmatch '(?i)(?:^|\s)-Config\s+"([^"]+)"') {
    throw "Task $TaskName has no quoted config path"
}
$Config = [IO.Path]::GetFullPath($Matches[1])
$RunningConfig = if ($RunningConfig) { [IO.Path]::GetFullPath($RunningConfig) } else { $Config }
$Pattern = '(?i)\bdaily\s+run\s+--config\s+"?' + [regex]::Escape($RunningConfig) + '"?(?:\s|$)'
$Processes = @(Get-CimInstance Win32_Process)
$Roots = @($Processes | Where-Object {
    [string]::Equals($_.ExecutablePath, $RunningBinary, [StringComparison]::OrdinalIgnoreCase) -and
    $_.CommandLine -match $Pattern
})

# Collect descendants before stopping Task Scheduler: it may terminate the
# supervisor immediately, leaving native children with dead parent IDs.
$Tree = @{}
$Depth = @{}
foreach ($Root in $Roots) {
    $Tree[[int]$Root.ProcessId] = $Root
    $Depth[[int]$Root.ProcessId] = 0
}
function Add-Descendants([object[]]$Snapshot) {
    do {
        $Previous = $Tree.Count
        foreach ($Process in $Snapshot) {
            $ParentId = [int]$Process.ParentProcessId
            if ($Tree.ContainsKey($ParentId) -and -not $Tree.ContainsKey([int]$Process.ProcessId) -and
                $Process.CreationDate -ge $Tree[$ParentId].CreationDate) {
                $Tree[[int]$Process.ProcessId] = $Process
                $Depth[[int]$Process.ProcessId] = $Depth[$ParentId] + 1
            }
        }
    } while ($Tree.Count -ne $Previous)
}
Add-Descendants $Processes

if ($PlanOnly) {
    [pscustomobject]@{
        task = $TaskName
        state = [string]$Task.State
        binary = $Binary
        running_binary = $RunningBinary
        config = $Config
        running_config = $RunningConfig
        process_ids = @($Tree.Keys | Sort-Object)
    } | ConvertTo-Json -Compress
    return
}

Stop-ScheduledTask -TaskName $TaskName
# Include a child launched after the first snapshot but before Task Scheduler
# finished stopping the supervisor.
Add-Descendants @(Get-CimInstance Win32_Process)
# Stop leaves before parents. Revalidate the creation time and executable to
# avoid killing a reused PID if a process exited during the task stop.
$Pending = @($Tree.Values | Sort-Object @{ Expression = { $Depth[[int]$_.ProcessId] }; Descending = $true })
$Stopped = @()
foreach ($Process in $Pending) {
    $Current = Get-CimInstance Win32_Process -Filter "ProcessId=$($Process.ProcessId)"
    if ($null -eq $Current) { continue }
    if ($Current.CreationDate -ne $Process.CreationDate -or
        -not [string]::Equals($Current.ExecutablePath, $Process.ExecutablePath, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Process $($Process.ProcessId) changed identity; remaining processes were not stopped"
    }
    Stop-Process -Id $Process.ProcessId -Force
    $Stopped += [int]$Process.ProcessId
}
[pscustomobject]@{ task = $TaskName; stopped_process_ids = $Stopped } | ConvertTo-Json -Compress
