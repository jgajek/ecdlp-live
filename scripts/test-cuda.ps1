# Run on the NVIDIA workstation. Synthetic targets only; never submits.
[CmdletBinding()]
param(
    [string]$Binary = (Join-Path $PSScriptRoot '../ecdlp.exe'),
    [int]$Device = 0,
    [int]$Seconds = 30,
    [int]$GpuThreads = 32768,
    [string]$OutputDirectory = 'benchmarks/cuda-workstation'
)
$ErrorActionPreference = 'Stop'
if ($Seconds -lt 1 -or $GpuThreads -lt 128 -or $GpuThreads -gt 65536) {
    throw 'Seconds must be positive and GpuThreads must be between 128 and 65536.'
}
$Binary = (Resolve-Path -LiteralPath $Binary).Path
if (Test-Path -LiteralPath $OutputDirectory) {
    throw "Choose a new OutputDirectory; refusing to overwrite $OutputDirectory"
}
New-Item -ItemType Directory -Path $OutputDirectory | Out-Null
& $Binary --version | Set-Content (Join-Path $OutputDirectory 'version.txt')
if ($LASTEXITCODE -ne 0) { throw 'Cannot read executable version' }
Get-FileHash -LiteralPath $Binary -Algorithm SHA256 |
    Select-Object Algorithm, Hash |
    ConvertTo-Json | Set-Content (Join-Path $OutputDirectory 'binary-sha256.json')
$SourceRecord = Join-Path (Split-Path -Parent $Binary) 'SOURCE.txt'
if (Test-Path -LiteralPath $SourceRecord) {
    Copy-Item -LiteralPath $SourceRecord -Destination (Join-Path $OutputDirectory 'SOURCE.txt')
}
& nvidia-smi | Set-Content (Join-Path $OutputDirectory 'nvidia-smi.txt')
if ($LASTEXITCODE -ne 0) { throw 'nvidia-smi failed' }
& $Binary cuda-check --device $Device 1> (Join-Path $OutputDirectory 'self-test.json') 2> (Join-Path $OutputDirectory 'self-test.log')
if ($LASTEXITCODE -ne 0) { throw 'CUDA hardware self-test failed; see self-test.log' }
foreach ($Curve in @('ecdlp-36', 'ecdlp-52', 'ecdlp-64', 'ecdlp-80', 'ecdlp-96', 'ss-36', 'ss-52')) {
    $Report = Join-Path $OutputDirectory "$Curve.json"
    & $Binary bench-cuda --curve $Curve --device $Device --gpu-threads $GpuThreads --seconds $Seconds 1> $Report 2> (Join-Path $OutputDirectory "$Curve.log")
    if ($LASTEXITCODE -ne 0) { throw "CUDA benchmark failed for $Curve" }
    $Result = Get-Content -Raw -LiteralPath $Report | ConvertFrom-Json
    if ($Result.reason -notin @('solved', 'time budget')) { throw "CUDA benchmark stopped unexpectedly: $($Result.reason)" }
    if ($Curve -in @('ecdlp-36', 'ss-36') -and -not $Result.recovered) {
        throw "The small known-answer test did not finish for $Curve; inspect logs and increase Seconds"
    }
}
$Fixture = Join-Path $PSScriptRoot '../fixtures/beacon-2026-12-06.json'
$Proof = Join-Path $OutputDirectory 'historical-36-proof.json'
$Checkpoint = Join-Path $OutputDirectory 'historical-36-checkpoint.json'
& $Binary solve --backend cuda --curve ecdlp-36 --handle CUDA_SELFTEST --date 2026-12-06 --beacon $Fixture --device $Device --gpu-threads $GpuThreads --max-seconds 120 --checkpoint $Checkpoint --out $Proof 1> (Join-Path $OutputDirectory 'historical-36.stdout.log') 2> (Join-Path $OutputDirectory 'historical-36.stderr.log')
if ($LASTEXITCODE -ne 0) { throw 'Historical daily solve/proof integration failed; inspect historical-36.stderr.log' }
& $Binary verify $Proof
if ($LASTEXITCODE -ne 0) { throw 'Historical daily proof verification failed' }
Write-Host "Hardware checks complete. Results: $OutputDirectory"
