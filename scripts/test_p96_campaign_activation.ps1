# The activation preflight must reject a live long solve and accept only a
# terminal short-curve plan with the matching scheduled daily action.
$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) ('p96-activation-test-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $root | Out-Null
try {
    $worker = Join-Path $root 'worker.ps1'
    $binary = Join-Path $root 'ecdlp.exe'
    $config = Join-Path $root 'short.json'
    $nvrtc = Join-Path $root 'nvrtc'
    New-Item -ItemType Directory -Path $nvrtc | Out-Null
    New-Item -ItemType File -Path $binary, $config | Out-Null
    Set-Content -LiteralPath $worker -Value @'
param($Binary,$DailyConfig,$TableCache,$NvrtcBin,$GuardTaskNamesCsv,
    [switch]$CampaignMode,[switch]$AutoTuneBlockInverse,[switch]$PlanOnly)
[pscustomobject]@{
    schema = 'ecdlp-participant/p96-precompute-plan/v1'
    campaign_mode = $true
    autotune_block_inverse = $false
    campaign_jobs = @([pscustomobject]@{curve='ecdlp-36';done=$true})
    campaign_guards = @(
        [pscustomobject]@{name='record';state='Ready'},
        [pscustomobject]@{name='char3';state='Ready'}
    )
    participant_gpu_pids = @()
} | ConvertTo-Json -Compress -Depth 4
'@
    function Get-TimeZone { [pscustomobject]@{Id='Eastern Standard Time'} }
    $global:testPrecompute = [pscustomobject]@{
        Actions = @([pscustomobject]@{
            Execute = (Join-Path $PSHOME 'powershell.exe')
            Arguments = '-File "old-worker.ps1"'
        })
        Principal = [pscustomobject]@{UserId='SYSTEM'}
        State = 'Ready'
        Triggers = @([pscustomobject]@{StartBoundary='2026-12-25T11:30:00-05:00'})
        Settings = [pscustomobject]@{ExecutionTimeLimit='PT18H'}
    }
    $global:testDaily = [pscustomobject]@{
        Actions = @([pscustomobject]@{
            Arguments = '-Binary "' + $binary + '" -Config "' + $config + '"'
        })
    }
    function Get-ScheduledTask {
        param([string]$TaskName, $ErrorAction)
        if ($TaskName -eq 'ecdlp-live-p96-public-precompute') { return $global:testPrecompute }
        if ($TaskName -eq 'ecdlp-live-daily-workstation') { return $global:testDaily }
        throw "Unexpected task: $TaskName"
    }
    $script = Join-Path $PSScriptRoot 'activate-workstation-p96-campaign.ps1'
    $args = @{
        WorkerScript = $worker
        Binary = $binary
        DailyConfig = $config
        TableCache = (Join-Path $root 'table.bin')
        NvrtcBin = $nvrtc
        BackupDirectory = (Join-Path $root 'backup')
        PlanOnly = $true
    }
    $ready = & $script @args | ConvertFrom-Json
    if (-not $ready.safe -or $ready.reasons.Count -ne 0 -or $ready.already_campaign) {
        throw 'Ready campaign plan was not accepted'
    }
    $workerText = Get-Content -LiteralPath $worker -Raw
    Set-Content -LiteralPath $worker -Value ($workerText.Replace(
        'participant_gpu_pids = @()', 'participant_gpu_pids = [pscustomobject]@{}'))
    $legacyEmpty = & $script @args | ConvertFrom-Json
    if (-not $legacyEmpty.safe) { throw 'Legacy empty GPU PID object blocked activation' }
    Set-Content -LiteralPath $worker -Value ($workerText.Replace(
        'participant_gpu_pids = @()', 'participant_gpu_pids = @(12345)'))
    $gpuBlocked = & $script @args | ConvertFrom-Json
    if ($gpuBlocked.safe -or
        $gpuBlocked.reasons -notcontains 'A participant GPU process is active') {
        throw 'Live participant GPU PID was not rejected'
    }
    Set-Content -LiteralPath $worker -Value ($workerText.Replace(
        'participant_gpu_pids = @()', 'participant_gpu_pids = [pscustomobject]@{unknown=1}'))
    $malformedFailed = $false
    try { & $script @args | Out-Null } catch { $malformedFailed = $true }
    if (-not $malformedFailed) { throw 'Malformed GPU PID plan was accepted' }
    Set-Content -LiteralPath $worker -Value $workerText
    function Export-ScheduledTask { param([string]$TaskName) '<Task/>' }
    function New-ScheduledTaskAction {
        param([string]$Execute, [string]$Argument, [string]$WorkingDirectory)
        [pscustomobject]@{Execute=$Execute;Arguments=$Argument;WorkingDirectory=$WorkingDirectory}
    }
    function New-ScheduledTaskTrigger {
        param([switch]$Daily, [datetime]$At)
        [pscustomobject]@{StartBoundary=$At.ToString('yyyy-MM-ddTHH:mm:ss')}
    }
    function New-ScheduledTaskSettingsSet {
        param([timespan]$ExecutionTimeLimit, [string]$MultipleInstances)
        [pscustomobject]@{
            ExecutionTimeLimit='P1D'
            MultipleInstances=$MultipleInstances
            StartWhenAvailable=$false
        }
    }
    function Set-ScheduledTask {
        param([string]$TaskName, $Action, $Trigger, $Settings)
        $global:testPrecompute.Actions = @($Action)
        $global:testPrecompute.Triggers = @($Trigger)
        $global:testPrecompute.Settings = $Settings
    }
    $applyArgs = $args.Clone()
    $applyArgs.Remove('PlanOnly')
    $applied = & $script @applyArgs | ConvertFrom-Json
    if (-not $applied.backup -or -not (Test-Path -LiteralPath $applied.backup)) {
        throw 'Successful activation did not save the old task XML'
    }
    $repeat = & $script @args | ConvertFrom-Json
    if (-not $repeat.already_campaign -or -not $repeat.safe) {
        throw 'Campaign task did not verify as idempotently installed'
    }
    $global:testPrecompute.Actions[0].Arguments = '-File "old-worker.ps1"'
    $global:testPrecompute.Triggers = @(
        [pscustomobject]@{StartBoundary='2026-12-25T11:30:00-05:00'}
    )
    $global:testPrecompute.Settings = [pscustomobject]@{ExecutionTimeLimit='PT18H'}
    function Set-ScheduledTask { throw 'Mock task update failed' }
    $global:testRolledBack = $false
    function Register-ScheduledTask {
        param([string]$TaskName, [string]$Xml, [switch]$Force)
        if ($Xml -eq '<Task/>' -and $Force) { $global:testRolledBack = $true }
    }
    $failed = $false
    try { & $script @applyArgs | Out-Null } catch { $failed = $true }
    if (-not $failed -or -not $global:testRolledBack) {
        throw 'Failed campaign task update did not attempt XML rollback'
    }
    $global:testPrecompute.State = 'Running'
    $global:testDaily.Actions[0].Arguments = '-Binary "old.exe" -Config "old.json"'
    $blocked = & $script @args | ConvertFrom-Json
    if ($blocked.safe -or $blocked.reasons.Count -ne 2 -or
        $blocked.reasons -notcontains 'Precomputation task is Running' -or
        $blocked.reasons -notcontains 'Daily task action does not use the campaign config and binary') {
        throw 'Live or mismatched daily task was not rejected'
    }
    'P96 campaign activation checks passed'
} finally {
    Remove-Item Function:Get-ScheduledTask -ErrorAction SilentlyContinue
    Remove-Item Function:Get-TimeZone -ErrorAction SilentlyContinue
    foreach ($name in @('Export-ScheduledTask', 'New-ScheduledTaskAction',
        'New-ScheduledTaskTrigger', 'New-ScheduledTaskSettingsSet',
        'Set-ScheduledTask', 'Register-ScheduledTask')) {
        Remove-Item -Path ('Function:' + $name) -ErrorAction SilentlyContinue
    }
    Remove-Variable testPrecompute, testDaily, testRolledBack `
        -Scope Global -ErrorAction SilentlyContinue
    if ([IO.Path]::GetFullPath($root).StartsWith([IO.Path]::GetFullPath([IO.Path]::GetTempPath()),
        [StringComparison]::OrdinalIgnoreCase)) {
        [IO.Directory]::Delete($root, $true)
    }
}
