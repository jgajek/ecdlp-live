# Exercise process-tree selection without touching Task Scheduler or real PIDs.
$ErrorActionPreference = 'Stop'
$global:Stopped = $false
$global:Killed = @()
$global:Queries = 0
$Start = [datetime]'2026-12-23T00:00:00Z'
$Binary = 'C:\fake\ecdlp.exe'
$global:ActionBinary = $Binary
$global:ActionConfig = 'C:\fake\daily.json'
function New-FakeProcess($Id, $Parent, $Exe, $Command, $Seconds) {
    [pscustomobject]@{
        ProcessId = $Id; ParentProcessId = $Parent; ExecutablePath = $Exe
        CommandLine = $Command; CreationDate = $Start.AddSeconds($Seconds)
    }
}
$global:Processes = @(
    (New-FakeProcess 100 50 $Binary '"C:\fake\ecdlp.exe" daily run --config "C:\fake\daily.json"' 0),
    (New-FakeProcess 101 100 $Binary '"C:\fake\ecdlp.exe" solve --curve ecdlp-96' 1),
    (New-FakeProcess 102 100 'C:\Windows\System32\conhost.exe' 'conhost.exe' 1),
    (New-FakeProcess 500 999 $Binary '"C:\fake\ecdlp.exe" daily run --config "C:\other\daily.json"' 0)
)
$global:LateChild = New-FakeProcess 103 101 'C:\Windows\System32\conhost.exe' 'conhost.exe' 2
function Get-ScheduledTask {
    [pscustomobject]@{ State = 'Running'; Actions = @([pscustomobject]@{
        Execute = 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe'
        Arguments = '-File "C:\fake\workstation-daily.ps1" -Binary "' + $global:ActionBinary + '" -Config "' + $global:ActionConfig + '"'
    }) }
}
function Get-CimInstance {
    param([string]$Class, [string]$Filter)
    if ($Filter) {
        $Id = [int]($Filter -replace '^ProcessId=', '')
        if ($global:ReusePid -and $Id -eq 103) {
            return New-FakeProcess 103 101 'C:\Windows\System32\conhost.exe' 'different process' 9
        }
        return @($global:Processes + $global:LateChild) | Where-Object { $_.ProcessId -eq $Id }
    }
    $global:Queries++
    if ($global:Queries -eq 1) { return $global:Processes }
    return @($global:Processes + $global:LateChild)
}
function Stop-ScheduledTask { $global:Stopped = $true }
function Stop-Process { param([int]$Id, [switch]$Force) $global:Killed += $Id }

$Script = Join-Path $PSScriptRoot 'stop-workstation-daily.ps1'
$Plan = (& $Script -TaskName test-task -PlanOnly) | ConvertFrom-Json
if ($Plan.process_ids -join ',' -ne '100,101,102' -or $global:Stopped -or $global:Killed.Count -ne 0) {
    throw "PlanOnly selected the wrong processes or changed state: $($Plan | ConvertTo-Json -Compress); queries=$global:Queries; data=$($global:Processes.Count); stopped=$global:Stopped; killed=$($global:Killed -join ',')"
}
$Result = (& $Script -TaskName test-task) | ConvertFrom-Json
if (-not $global:Stopped -or $global:Killed.Count -ne 4 -or
    $global:Killed[-1] -ne 100 -or
    [array]::IndexOf($global:Killed, 103) -gt [array]::IndexOf($global:Killed, 101) -or
    $global:Killed -contains 500 -or
    $Result.stopped_process_ids.Count -ne 4) {
    throw "Stop selected the wrong process tree: $($global:Killed -join ',')"
}
$global:Stopped = $false
$global:Killed = @()
$global:Queries = 0
$global:ReusePid = $true
$Rejected = $false
try { & $Script -TaskName test-task | Out-Null } catch {
    $Rejected = $_.Exception.Message -match 'changed identity'
}
if (-not $Rejected -or -not $global:Stopped -or $global:Killed.Count -ne 0) {
    throw 'PID reuse was not rejected before any process termination'
}
$global:ActionBinary = 'C:\fake\ecdlp-v90.exe'
$global:ActionConfig = 'C:\fake\daily-v90.json'
$global:ReusePid = $false
$global:Queries = 0
$StagedPlan = (& $Script -TaskName test-task -RunningBinary $Binary -RunningConfig 'C:\fake\daily.json' -PlanOnly) | ConvertFrom-Json
if ($StagedPlan.binary -ne $global:ActionBinary -or $StagedPlan.running_binary -ne $Binary -or
    $StagedPlan.config -ne $global:ActionConfig -or $StagedPlan.running_config -ne 'C:\fake\daily.json' -or
    $StagedPlan.process_ids -join ',' -ne '100,101,102') {
    throw 'Staged task action did not select the old running process tree'
}
$global:Stopped = $false
$global:Killed = @()
$global:Queries = 0
$StagedStop = (& $Script -TaskName test-task -RunningBinary $Binary -RunningConfig 'C:\fake\daily.json') | ConvertFrom-Json
if (-not $global:Stopped -or $global:Killed.Count -ne 4 -or
    $global:Killed[-1] -ne 100 -or $global:Killed -contains 500 -or
    $StagedStop.stopped_process_ids.Count -ne 4) {
    throw 'Staged task action stopped the wrong process tree'
}
Write-Output 'stop-workstation-daily mock process-tree test passed'
