# The handoff must not discard unfinished or unsubmitted source-profile work.
$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) ('daily-cutover-test-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $root | Out-Null
try {
    $source = Join-Path $root 'source.ps1'
    $target = Join-Path $root 'target.ps1'
    $sourceConfig = Join-Path $root 'source.json'
    $targetConfig = Join-Path $root 'target.json'
    Set-Content -LiteralPath $sourceConfig -Value '{"curves":["bn-96"]}'
    Set-Content -LiteralPath $targetConfig -Value '{"curves":["ecdlp-36"]}'
    Set-Content -LiteralPath $source -Value @'
$global:LASTEXITCODE = 0
Get-Content -LiteralPath $env:TEST_CUTOVER_SOURCE -Raw
'@
    Set-Content -LiteralPath $target -Value @'
$global:LASTEXITCODE = 0
Get-Content -LiteralPath $env:TEST_CUTOVER_TARGET -Raw
'@
    $env:TEST_CUTOVER_SOURCE = Join-Path $root 'source-status.json'
    $env:TEST_CUTOVER_TARGET = Join-Path $root 'target-status.json'
    $global:testCutoverTask = [pscustomobject]@{
        State = 'Running'
        Actions = @([pscustomobject]@{
            Execute = (Join-Path $PSHOME 'powershell.exe')
            Arguments = '-NoProfile -File "C:\ops\workstation-daily.ps1"' +
                ' -Binary "' + $target + '" -Config "' + $targetConfig + '"'
        })
    }
    function Get-ScheduledTask {
        param([string]$TaskName)
        if ($TaskName -ne 'ecdlp-live-daily-workstation') { throw 'Unexpected task' }
        $global:testCutoverTask
    }
    function Get-CimInstance { @() }
    $script = Join-Path $PSScriptRoot 'cutover-workstation-daily.ps1'
    $args = @{
        RunningBinary = $source
        RunningConfig = $sourceConfig
        ExpectedUtcDate = '2026-12-25'
        PlanOnly = $true
    }
    function Write-Status([string]$path, [string]$curve, [string]$state,
            [long]$used, [long]$budget, [bool]$locked) {
        [pscustomobject]@{jobs=@([pscustomobject]@{
            curve=$curve;status=$state;budget_used_ms=$used
            budget_seconds=$budget;process_lock_held=$locked
        })} | ConvertTo-Json -Compress -Depth 4 | Set-Content -LiteralPath $path
    }
    Write-Status $env:TEST_CUTOVER_TARGET 'ecdlp-36' 'submitted' 0 600 $false
    Write-Status $env:TEST_CUTOVER_SOURCE 'bn-96' 'running' 0 100 $true
    $running = & $script @args | ConvertFrom-Json
    if ($running.safe -or $running.running_unfinished -notcontains 'bn-96:running') {
        throw 'Live source job was not rejected'
    }
    Write-Status $env:TEST_CUTOVER_SOURCE 'bn-96' 'stopped' 99000 100 $false
    $resumable = & $script @args | ConvertFrom-Json
    if ($resumable.safe -or $resumable.running_unfinished -notcontains 'bn-96:stopped') {
        throw 'Resumable source job was not rejected'
    }
    Write-Status $env:TEST_CUTOVER_SOURCE 'bn-96' 'submission-pending' 100000 100 $false
    $pending = & $script @args | ConvertFrom-Json
    if ($pending.safe -or $pending.running_unfinished -notcontains 'bn-96:submission-pending') {
        throw 'Unsubmitted source proof was not rejected'
    }
    Write-Status $env:TEST_CUTOVER_SOURCE 'bn-96' 'stopped' 100000 100 $false
    $done = & $script @args | ConvertFrom-Json
    if (-not $done.safe -or $done.running_unfinished.Count -or $done.target_unfinished.Count) {
        throw 'Exhausted source job was not accepted'
    }
    # Status reads the shared day state and can report jobs omitted from the
    # replacement profile. They must not keep a finished short profile open.
    [pscustomobject]@{jobs=@(
        [pscustomobject]@{curve='ecdlp-36';status='submitted';budget_used_ms=0;
            budget_seconds=600;process_lock_held=$false},
        [pscustomobject]@{curve='ecdlp-96';status='stopped';budget_used_ms=0;
            budget_seconds=82800;process_lock_held=$false},
        [pscustomobject]@{curve='bn-96';status='running';budget_used_ms=0;
            budget_seconds=82800;process_lock_held=$true}
    )} | ConvertTo-Json -Compress -Depth 4 |
        Set-Content -LiteralPath $env:TEST_CUTOVER_TARGET
    $sharedState = & $script @args | ConvertFrom-Json
    if (-not $sharedState.safe -or $sharedState.target_unfinished.Count) {
        throw 'Persisted jobs omitted from target profile blocked cutover'
    }
    Write-Status $env:TEST_CUTOVER_TARGET 'ecdlp-36' 'submitted' 0 600 $false
    Write-Status $env:TEST_CUTOVER_SOURCE 'bn-96' 'stopped' 100000 100 $true
    $locked = & $script @args | ConvertFrom-Json
    if ($locked.safe -or $locked.running_unfinished -notcontains 'bn-96:stopped') {
        throw 'Locked source job was not rejected'
    }
    Write-Status $env:TEST_CUTOVER_SOURCE 'bn-96' 'stopped' 100000 100 $false
    Write-Status $env:TEST_CUTOVER_TARGET 'ecdlp-36' 'stopped' 0 600 $false
    $targetPending = & $script @args | ConvertFrom-Json
    if ($targetPending.safe -or $targetPending.target_unfinished -notcontains 'ecdlp-36:stopped') {
        throw 'Unfinished target job was not rejected'
    }
    'Daily cutover source and target gates passed'
} finally {
    Remove-Item Function:Get-ScheduledTask, Function:Get-CimInstance, Function:Write-Status `
        -ErrorAction SilentlyContinue
    Remove-Variable testCutoverTask -Scope Global -ErrorAction SilentlyContinue
    Remove-Item Env:TEST_CUTOVER_SOURCE, Env:TEST_CUTOVER_TARGET -ErrorAction SilentlyContinue
    if ([IO.Path]::GetFullPath($root).StartsWith([IO.Path]::GetFullPath([IO.Path]::GetTempPath()),
        [StringComparison]::OrdinalIgnoreCase)) {
        [IO.Directory]::Delete($root, $true)
    }
}
