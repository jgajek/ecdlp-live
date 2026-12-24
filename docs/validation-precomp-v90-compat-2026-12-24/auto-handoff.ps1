# One-time workstation task wrapper. Two triggers allow a late daily P96
# finish; the handoff script is the authority for every safety precondition.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$handoff = Join-Path $PSScriptRoot 'handoff.ps1'
$log = Join-Path $PSScriptRoot 'auto-handoff.log'
$resultPath = Join-Path $PSScriptRoot 'result.json'
function Log([string]$message) {
    Add-Content -LiteralPath $log -Encoding UTF8 `
        -Value ('{0:o} {1}' -f [datetime]::UtcNow, $message)
}
try {
    Log 'Checking readiness'
    $plan = & $handoff | ConvertFrom-Json
    Log ("Ready=$($plan.safe) daily=$($plan.daily_status) lock=$($plan.daily_lock_held) " +
        "live_p96=$($plan.live_p96_processes) task=$($plan.precompute_task_state) " +
        "gpu_free_mib=$($plan.gpu_free_mib)")
    if (-not $plan.safe) { return }
    if (Test-Path -LiteralPath $resultPath) {
        throw 'A validation result already exists; refusing another run'
    }
    $result = & $handoff -Run
    if ($result.Count -ne 1) { throw 'Validation returned no unique result' }
    if (($result | ConvertFrom-Json).schema -ne
        'ecdlp-participant/p96-full-handoff-result/v1') {
        throw 'Validation returned an unexpected result schema'
    }
    $result | Set-Content -LiteralPath $resultPath -Encoding UTF8
    Log 'Full-size cache migration passed and result.json was saved'
} catch {
    Log ("Error: $_")
    throw
}
