[CmdletBinding()]
param(
    [string]$RuntimeRoot = 'C:\Users\jgaje\ecdlp-live-runtime'
)
$ErrorActionPreference = 'Stop'
$experiment = Join-Path $RuntimeRoot 'experiments\ss192-targeted-q-2026-12-22'
$binary = Join-Path $experiment 'ecdlp-current.exe'
$base = Join-Path $RuntimeRoot 'experiments\ss192-poly-2026-12-22\selected-base100k.json'
$ideals = Join-Path $experiment 'q-ideals.json'
$batch = Join-Path $experiment 'batch-root-r1024'
function Assert-Hash([string]$Path, [string]$Expected) {
    if (!(Test-Path -LiteralPath $Path -PathType Leaf)) { throw "Missing $Path" }
    $actual = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
    if ($actual -ne $Expected) { throw "SHA-256 mismatch for $Path" }
}
try {
    Assert-Hash $binary '0A68533F0A41C7D8B8A168CFBEE00C696B53B0EE957025B3D07586474C02BDDC'
    Assert-Hash $base '63F9893A421ABF7B8D4BF0463F904C5DC69CE57072BAFFBFB5BB198C489D6469'
    Assert-Hash $ideals '53272A28C3FBBFBFB2D25163315025EB4B12322DA9E71714552DCB43960B3D01'
    [Diagnostics.Process]::GetCurrentProcess().ProcessorAffinity = [IntPtr]65535
    if (Test-Path -LiteralPath (Join-Path $batch 'batch.json')) {
        $args = @('sieve','collect-batch','--directory',$batch,'--workers','8','--seconds','900','--rows','1000000')
    } elseif (!(Test-Path -LiteralPath $batch)) {
        $args = @('sieve','collect-batch','--directory',$batch,'--factor-base',$base,'--q-ideals',$ideals,
            '--quadratic-only','--quadratic-root','--share-base','--norm-cofactor-seeds','--jobs','64',
            '--radius','1024','--b-max','1024','--physical-bound','1000000',
            '--large-primes','1','--large-prime-bound','10000000000','--cofactor-work','100000',
            '--workers','8','--seconds','900','--rows','1000000')
    } else {
        throw 'Existing incomplete batch directory'
    }
    & $binary @args 1> (Join-Path $experiment 'collect.stdout.log') 2> (Join-Path $experiment 'collect.stderr.log')
    if ($LASTEXITCODE -ne 0) { throw "Collector exited $LASTEXITCODE" }
    & $binary sieve batch-status $batch 1> (Join-Path $experiment 'status.stdout.json') 2> (Join-Path $experiment 'status.stderr.log')
    if ($LASTEXITCODE -ne 0) { throw 'Native batch replay failed' }
    Write-Output (Get-Content -Raw -LiteralPath (Join-Path $experiment 'status.stdout.json'))
} catch {
    [IO.File]::WriteAllText((Join-Path $experiment 'task-error.log'),($_ | Out-String),[Text.UTF8Encoding]::new($false))
    exit 1
}
