param(
    [Parameter(Mandatory = $true)]
    [ValidatePattern('^[A-Za-z0-9_]{1,15}$')]
    [string]$Handle,
    [int]$Threads = 22,
    [long]$MaxSeconds = 86400,
    [string]$Date = '2026-12-06'
)
$ErrorActionPreference = 'Stop'
$workspace = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $workspace
$runFolder = Join-Path $workspace 'runs'
New-Item -ItemType Directory -Force -Path $runFolder | Out-Null
$statePath = Join-Path $runFolder "ecdlp-80-$Date.json"
if (Test-Path -LiteralPath $statePath) {
    $previous = Get-Content -LiteralPath $statePath -Raw | ConvertFrom-Json
    if ($previous.status -eq 'running' -and (Get-Process -Id $previous.process_id -ErrorAction SilentlyContinue)) {
        throw "A run is already active under process $($previous.process_id)."
    }
}
$state = [ordered]@{
    status = 'running'
    process_id = $PID
    started_utc = [DateTimeOffset]::UtcNow.ToString('o')
    date = $Date
    curve = 'ecdlp-80'
    handle = $Handle
    threads = $Threads
    max_seconds = $MaxSeconds
    checkpoint = 'checkpoints/ecdlp-80-34570612.bin'
    progress_log = 'runs/ecdlp-80.stderr.log'
    result_log = 'runs/ecdlp-80.stdout.log'
}
$state | ConvertTo-Json | Set-Content -LiteralPath $statePath -Encoding utf8
try {
    if ($Date -ne '2026-12-06') { throw 'This runner is bound to the validated December 6 beacon; use the CLI for other dates.' }
    & ./target/release/ecdlp-participant.exe solve --curve ecdlp-80 --handle $Handle --date $Date --beacon fixtures/beacon-2026-12-06.json --threads $Threads --max-seconds $MaxSeconds --checkpoint checkpoints/ecdlp-80-34570612.bin
    $state.exit_code = $LASTEXITCODE
    $state.status = if ($LASTEXITCODE -eq 0) { 'solved' } else { 'stopped' }
} catch {
    $state.status = 'failed'
    $state.error = $_.Exception.Message
    throw
} finally {
    $state.finished_utc = [DateTimeOffset]::UtcNow.ToString('o')
    $state | ConvertTo-Json | Set-Content -LiteralPath $statePath -Encoding utf8
}
