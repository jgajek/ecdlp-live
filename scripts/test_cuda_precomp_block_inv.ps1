param(
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$Beacon,
    [Parameter(Mandatory = $true)][string]$Handle,
    [Parameter(Mandatory = $true)][string]$OutDir
)

$ErrorActionPreference = 'Stop'
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$Beacon = (Resolve-Path -LiteralPath $Beacon).Path
$OutDir = [IO.Path]::GetFullPath($OutDir)
if (Test-Path -LiteralPath $OutDir) {
    throw "Output directory already exists: $OutDir"
}
New-Item -ItemType Directory -Path $OutDir | Out-Null
$Cache = Join-Path $OutDir 'ecdlp36-public.bin'
$PreviousMode = [Environment]::GetEnvironmentVariable('ECDLP_CUDA_PRECOMP_BLOCK_INV', 'Process')
$PreviousP96 = [Environment]::GetEnvironmentVariable('ECDLP_CUDA_P96_SPECIAL', 'Process')

function Invoke-Client([string]$Name, [string[]]$Arguments) {
    $stdout = Join-Path $OutDir "$Name.stdout.txt"
    $stderr = Join-Path $OutDir "$Name.stderr.txt"
    $process = Start-Process -FilePath $Binary -ArgumentList $Arguments `
        -WorkingDirectory $OutDir -RedirectStandardOutput $stdout -RedirectStandardError $stderr `
        -WindowStyle Hidden -PassThru -Wait
    if ($process.ExitCode -ne 0) {
        $tail = [IO.File]::ReadAllLines($stderr) | Select-Object -Last 12
        throw "$Name failed with exit $($process.ExitCode): $($tail -join ' | ')"
    }
    return $stdout
}

function Solve-Control([string]$Name, [bool]$Cooperative) {
    if ($Cooperative) { $env:ECDLP_CUDA_PRECOMP_BLOCK_INV = '1' }
    else { Remove-Item Env:ECDLP_CUDA_PRECOMP_BLOCK_INV -ErrorAction SilentlyContinue }
    $proofDir = Join-Path $OutDir $Name
    New-Item -ItemType Directory -Path $proofDir | Out-Null
    $arguments = @('cuda-precomputed', '--curve', 'ecdlp-36', '--handle', $Handle,
        '--beacon-series', ('"' + $Beacon + '"'), '--out-dir', ('"' + $proofDir + '"'),
        '--table-cache', ('"' + $Cache + '"'), '--table-bits', '12', '--dp-bits', '4',
        '--gpu-threads', '8192', '--build-seconds', '60', '--max-seconds', '60')
    $stdout = Invoke-Client $Name $arguments
    $result = [IO.File]::ReadAllText($stdout) | ConvertFrom-Json
    $proofs = @(Get-ChildItem -LiteralPath $proofDir -Filter '*.json' -File)
    if ($proofs.Count -ne 1 -or $result.curve -ne 'ecdlp-36' -or
        [bool]$result.cache_loaded -ne $Cooperative) {
        throw "Unexpected $Name result or proof count"
    }
    Invoke-Client -Name "$Name-verify" -Arguments @('verify', ('"' + $proofs[0].FullName + '"')) | Out-Null
    return [pscustomobject]@{
        mode = $Name
        cache_loaded = [bool]$result.cache_loaded
        proof = $proofs[0].FullName
        preparation_seconds = $result.preparation_seconds
        search_seconds = $result.search_seconds
    }
}

try {
    $generic = Solve-Control 'generic' $false
    $before = (Get-FileHash -LiteralPath $Cache -Algorithm SHA256).Hash
    $cooperative = Solve-Control 'cooperative' $true
    $after = (Get-FileHash -LiteralPath $Cache -Algorithm SHA256).Hash
    if ($before -ne $after) { throw 'Cross-variant cache reload changed the public table' }
    $p96Cache = Join-Path $OutDir 'p96-tiny.bin'
    $p96Args = @('cuda-prepare-table', '--curve', 'ecdlp-96',
        '--table-cache', ('"' + $p96Cache + '"'), '--table-bits', '8', '--dp-bits', '8',
        '--gpu-threads', '8192', '--build-seconds', '60')
    $env:ECDLP_CUDA_PRECOMP_BLOCK_INV = '1'
    $env:ECDLP_CUDA_P96_SPECIAL = '1'
    $p96BuildOutput = Invoke-Client -Name 'p96-cooperative-build' -Arguments $p96Args
    $p96Build = [IO.File]::ReadAllText($p96BuildOutput) | ConvertFrom-Json
    if ($p96Build.cache_loaded -or !$p96Build.cache_verified -or !$p96Build.p96_special -or
        $p96Build.stored_endpoints -ne 256) {
        throw 'Unexpected cooperative P96 table build result'
    }
    $p96Before = (Get-FileHash -LiteralPath $p96Cache -Algorithm SHA256).Hash
    Remove-Item Env:ECDLP_CUDA_PRECOMP_BLOCK_INV -ErrorAction SilentlyContinue
    Remove-Item Env:ECDLP_CUDA_P96_SPECIAL -ErrorAction SilentlyContinue
    $p96ReloadOutput = Invoke-Client -Name 'p96-generic-reload' -Arguments $p96Args
    $p96Reload = [IO.File]::ReadAllText($p96ReloadOutput) | ConvertFrom-Json
    $p96After = (Get-FileHash -LiteralPath $p96Cache -Algorithm SHA256).Hash
    if (!$p96Reload.cache_loaded -or !$p96Reload.cache_verified -or $p96Reload.p96_special -or
        $p96Before -ne $p96After) {
        throw 'Generic reload changed or rejected the cooperative P96 table'
    }
    $summary = [pscustomobject]@{
        curve = 'ecdlp-36'
        table_sha256 = $after
        generic = $generic
        cooperative = $cooperative
        p96_tiny_table_sha256 = $p96After
        p96_cooperative_build_generic_reload = $true
        native_verification = $true
        submitted = $false
    }
    $json = $summary | ConvertTo-Json -Depth 5
    [IO.File]::WriteAllText((Join-Path $OutDir 'summary.json'), $json + [Environment]::NewLine,
        (New-Object Text.UTF8Encoding($false)))
    $json
} finally {
    [Environment]::SetEnvironmentVariable('ECDLP_CUDA_PRECOMP_BLOCK_INV', $PreviousMode, 'Process')
    [Environment]::SetEnvironmentVariable('ECDLP_CUDA_P96_SPECIAL', $PreviousP96, 'Process')
}
