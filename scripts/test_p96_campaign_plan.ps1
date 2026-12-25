# Exercise the campaign gate without CUDA hardware, a real daily runner, or a build.
$ErrorActionPreference = 'Stop'
$scratch = Join-Path ([IO.Path]::GetTempPath()) ('ecdlp-p96-campaign-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratch -ErrorAction Stop | Out-Null
$binary = Join-Path $scratch 'mock-binary.ps1'
$config = Join-Path $scratch 'daily.json'
$status = Join-Path $scratch 'status.json'
$worker = Join-Path $PSScriptRoot 'workstation-precompute-p96.ps1'
try {
    [IO.File]::WriteAllText($binary, @'
if ($args.Count -lt 2 -or $args[0] -ne 'daily' -or $args[1] -ne 'status') {
    throw 'Unexpected mock binary invocation'
}
Get-Content -LiteralPath (Join-Path $PSScriptRoot 'status.json') -Raw
$global:LASTEXITCODE = 0
'@)
    [IO.File]::WriteAllText($config, '{"submit":true,"curves":["ecdlp-36","ecdlp-52"]}')
    [IO.File]::WriteAllText($status, '{"jobs":[{"curve":"ecdlp-36","status":"submitted","process_lock_held":false,"budget_used_ms":0,"budget_seconds":600},{"curve":"ecdlp-52","status":"stopped","process_lock_held":false,"budget_used_ms":600000,"budget_seconds":600}]}')
    function global:nvidia-smi {
        $global:LASTEXITCODE = 0
        if (($args -join ' ') -match 'memory.free') { '22000' }
        elseif (($args -join ' ') -match 'compute-apps') { '4242' }
    }
    function global:Get-Process {
        [CmdletBinding()]
        param([string]$Name)
        if ($Name -eq 'ecdlp') { [pscustomobject]@{ Id = 4242 } }
    }
    function global:Get-ScheduledTask {
        [CmdletBinding()]
        param([string]$TaskName)
        if ($TaskName -eq 'mock-sprint') {
            [pscustomobject]@{ State = 'Running' }
        }
    }
    $plan = & $worker -Binary $binary -DailyConfig $config -TableCache (Join-Path $scratch 'table.bin') `
        -NvrtcBin $scratch -CampaignMode -PlanOnly | ConvertFrom-Json
    if (-not $plan.campaign_mode -or @($plan.campaign_jobs).Count -ne 2 -or
        @($plan.campaign_jobs | Where-Object { -not $_.done }).Count -ne 0 -or
        @($plan.participant_gpu_pids).Count -ne 1 -or
        [int]$plan.participant_gpu_pids[0] -ne 4242) {
        throw 'Campaign plan failed to identify complete short jobs and a competing GPU process'
    }
    $guarded = & $worker -Binary $binary -DailyConfig $config -TableCache (Join-Path $scratch 'table.bin') `
        -NvrtcBin $scratch -CampaignMode -GuardTaskNamesCsv mock-sprint -PlanOnly | ConvertFrom-Json
    if (@($guarded.campaign_guards).Count -ne 1 -or
        $guarded.campaign_guards[0].state -ne 'Running') {
        throw 'Campaign plan missed a running guard task'
    }
    [IO.File]::WriteAllText($status, '{"jobs":[{"curve":"ecdlp-36","status":"submitted","process_lock_held":false,"budget_used_ms":0,"budget_seconds":600},{"curve":"ecdlp-52","status":"running","process_lock_held":true,"budget_used_ms":1000,"budget_seconds":600}]}')
    $plan = & $worker -Binary $binary -DailyConfig $config -TableCache (Join-Path $scratch 'table.bin') `
        -NvrtcBin $scratch -CampaignMode -PlanOnly | ConvertFrom-Json
    if (@($plan.campaign_jobs | Where-Object { -not $_.done }).Count -ne 1) {
        throw 'Campaign plan accepted a still-running daily job'
    }
    [IO.File]::WriteAllText($config, '{"submit":true,"curves":["ecdlp-36","ecdlp-96"]}')
    $rejected = $false
    try {
        & $worker -Binary $binary -DailyConfig $config -TableCache (Join-Path $scratch 'table.bin') `
            -NvrtcBin $scratch -CampaignMode -PlanOnly *> $null
    } catch { $rejected = $true }
    if (-not $rejected) { throw 'Campaign plan accepted a long daily curve' }
    [IO.File]::WriteAllText($config, '{"submit":true,"curves":["ecdlp-96","bn-96"]}')
    [IO.File]::WriteAllText($status, '{"jobs":[{"curve":"ecdlp-96","status":"stopped","process_lock_held":false,"budget_used_ms":1000,"budget_seconds":1},{"curve":"bn-96","status":"running","process_lock_held":true,"budget_used_ms":0,"budget_seconds":1}]}')
    $ordinary = & $worker -Binary $binary -DailyConfig $config -TableCache (Join-Path $scratch 'table.bin') `
        -NvrtcBin $scratch -SerialBn96FromUtcDate ([datetime]::UtcNow.ToString('yyyy-MM-dd')) `
        -PlanOnly | ConvertFrom-Json
    if ($ordinary.campaign_mode -or -not $ordinary.p96_done -or $ordinary.bn96_done) {
        throw 'Ordinary serial scheduler plan regressed'
    }
    'P96 campaign plan checks passed'
} finally {
    Remove-Item Function:\nvidia-smi,Function:\Get-Process,Function:\Get-ScheduledTask `
        -ErrorAction SilentlyContinue
    foreach ($path in @($binary, $config, $status)) {
        Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
    }
    Remove-Item -LiteralPath $scratch -Force -ErrorAction SilentlyContinue
}
