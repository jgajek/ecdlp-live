# Register the persistent CUDA daily runner as a startup task. Run elevated.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$Config,
    [Parameter(Mandatory = $true)][string]$NvrtcBin,
    [Parameter(Mandatory = $true)][string]$Supervisor,
    [long]$AffinityMask = 0,
    [string]$TaskName = 'ecdlp-live-daily-workstation'
)
$ErrorActionPreference = 'Stop'
if ($AffinityMask -lt 0) { throw 'AffinityMask must be nonnegative' }
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$Config = (Resolve-Path -LiteralPath $Config).Path
$NvrtcBin = (Resolve-Path -LiteralPath $NvrtcBin).Path
$Supervisor = (Resolve-Path -LiteralPath $Supervisor).Path
if (-not (Test-Path -LiteralPath (Join-Path $NvrtcBin 'nvrtc64_120_0.dll'))) {
    throw "NVRTC is missing from $NvrtcBin"
}
& $Binary daily status --config $Config | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'Daily configuration did not validate' }
$Quote = { param([string]$Value) '"' + $Value.Replace('"', '\"') + '"' }
$PowerShell = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$Arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File ' +
    (& $Quote $Supervisor) + ' -Binary ' + (& $Quote $Binary) +
    ' -Config ' + (& $Quote $Config) + ' -NvrtcBin ' + (& $Quote $NvrtcBin)
if ($AffinityMask -ne 0) { $Arguments += ' -AffinityMask ' + $AffinityMask }
$Action = New-ScheduledTaskAction -Execute $PowerShell -Argument $Arguments -WorkingDirectory (Split-Path -Parent $Config)
$Trigger = New-ScheduledTaskTrigger -AtStartup
$Principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
$Settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) -StartWhenAvailable
Register-ScheduledTask -TaskName $TaskName -Action $Action -Trigger $Trigger -Principal $Principal -Settings $Settings -Description 'ECDLP CUDA daily solves, checkpointing and verified submission' -Force | Out-Null
Start-ScheduledTask -TaskName $TaskName
Write-Host "Registered and started $TaskName"
