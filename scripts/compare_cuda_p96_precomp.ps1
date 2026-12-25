param(
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$OutDir,
    [ValidateRange(8, 29)][int]$TableBits = 16,
    [ValidateRange(1, 24)][int]$DpBits = 8,
    [ValidateRange(128, 131072)][int]$GpuThreads = 32768,
    [ValidateRange(1, 86400)][int]$BuildSeconds = 1800,
    [bool]$P96Special = $true
)

# Four independent builds in ABBA order compare the public-table kernels on
# the same ECDLP-96 geometry. This is a preparation diagnostic, not a curve
# solve or a headline benchmark. Run only during an uncontended GPU window.
$ErrorActionPreference = 'Stop'
if ($GpuThreads % 128 -ne 0) {
    throw 'GPU threads must be divisible by 128 for cooperative inversion'
}
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$OutDir = [IO.Path]::GetFullPath($OutDir)
if (Test-Path -LiteralPath $OutDir) {
    throw "Output directory already exists: $OutDir"
}
New-Item -ItemType Directory -Path $OutDir | Out-Null

$PreviousBlock = [Environment]::GetEnvironmentVariable('ECDLP_CUDA_PRECOMP_BLOCK_INV', 'Process')
$PreviousSpecial = [Environment]::GetEnvironmentVariable('ECDLP_CUDA_P96_SPECIAL', 'Process')

function Set-Variant([bool]$Cooperative) {
    if ($Cooperative) { $env:ECDLP_CUDA_PRECOMP_BLOCK_INV = '1' }
    else { Remove-Item Env:ECDLP_CUDA_PRECOMP_BLOCK_INV -ErrorAction SilentlyContinue }
    if ($P96Special) { $env:ECDLP_CUDA_P96_SPECIAL = '1' }
    else { Remove-Item Env:ECDLP_CUDA_P96_SPECIAL -ErrorAction SilentlyContinue }
}

function Invoke-Prepare([string]$Name, [string]$Cache) {
    $stdout = Join-Path $OutDir "$Name.stdout.txt"
    $stderr = Join-Path $OutDir "$Name.stderr.txt"
    $arguments = @('cuda-prepare-table', '--curve', 'ecdlp-96',
        '--table-cache', ('"' + $Cache + '"'), '--table-bits', "$TableBits",
        '--dp-bits', "$DpBits", '--gpu-threads', "$GpuThreads",
        '--build-seconds', "$BuildSeconds")
    $process = Start-Process -FilePath $Binary -ArgumentList $arguments `
        -WorkingDirectory $OutDir -RedirectStandardOutput $stdout -RedirectStandardError $stderr `
        -WindowStyle Hidden -PassThru -Wait
    $process.Refresh()
    $exitCode = $process.ExitCode
    if ($null -ne $exitCode -and $exitCode -ne 0) {
        $tail = [IO.File]::ReadAllLines($stderr) | Select-Object -Last 12
        throw "$Name failed with exit $exitCode`: $($tail -join ' | ')"
    }
    $result = [IO.File]::ReadAllText($stdout) | ConvertFrom-Json
    if ($null -eq $exitCode -and
        (-not (Test-Path -LiteralPath $Cache) -or
         -not [bool]$result.cache_verified -or
         (Get-Content -LiteralPath $stderr -Tail 1) -match '^Error:')) {
        throw "$Name exited without a usable process status or verified cache"
    }
    return $result
}

try {
    $runs = @()
    $order = @($false, $true, $true, $false)
    for ($i = 0; $i -lt $order.Count; $i++) {
        $cooperative = $order[$i]
        $mode = if ($cooperative) { 'cooperative' } else { 'ordinary' }
        $name = '{0:D2}-{1}' -f ($i + 1), $mode
        $cache = Join-Path $OutDir "$name.bin"
        Set-Variant $cooperative
        $build = Invoke-Prepare $name $cache
        if ($build.curve -ne 'ecdlp-96' -or $build.cache_loaded -or
            !$build.cache_verified -or [bool]$build.p96_special -ne $P96Special -or
            [double]$build.table_build_seconds -le 0 -or
            [long]$build.stored_endpoints -ne [long][math]::Pow(2, $TableBits)) {
            throw "Unexpected build result for $name"
        }
        $before = (Get-FileHash -LiteralPath $cache -Algorithm SHA256).Hash
        # Load the entire saved file with the opposite kernel. The cache format
        # and public walk must remain usable across the two implementations.
        Set-Variant (!$cooperative)
        $reload = Invoke-Prepare "$name-reload" $cache
        $after = (Get-FileHash -LiteralPath $cache -Algorithm SHA256).Hash
        if (!$reload.cache_loaded -or !$reload.cache_verified -or
            [bool]$reload.p96_special -ne $P96Special -or
            $before -ne $after) {
            throw "Cross-variant reload failed for $name"
        }
        $runs += [pscustomobject]@{
            position = $i + 1
            mode = $mode
            preparation_seconds = [double]$build.preparation_seconds
            table_build_seconds = [double]$build.table_build_seconds
            reload_seconds = [double]$reload.preparation_seconds
            stored_endpoints = [long]$build.stored_endpoints
            cache_bytes = [long]$build.cache_bytes
            cache_sha256 = $after
        }
        $runs[-1] | ConvertTo-Json -Compress
    }
    $ordinary = @($runs | Where-Object mode -eq 'ordinary' | ForEach-Object table_build_seconds)
    $cooperative = @($runs | Where-Object mode -eq 'cooperative' | ForEach-Object table_build_seconds)
    $summary = [pscustomobject]@{
        schema = 'ecdlp-participant/p96-precomp-comparison/v1'
        executable_sha256 = (Get-FileHash -LiteralPath $Binary -Algorithm SHA256).Hash
        table_bits = $TableBits
        dp_bits = $DpBits
        gpu_threads = $GpuThreads
        p96_special = $P96Special
        order = 'ordinary, cooperative, cooperative, ordinary'
        runs = $runs
        ordinary_mean_build_seconds = [double](($ordinary | Measure-Object -Average).Average)
        cooperative_mean_build_seconds = [double](($cooperative | Measure-Object -Average).Average)
        signed_curve_solves = 0
    }
    $json = $summary | ConvertTo-Json -Depth 5
    [IO.File]::WriteAllText((Join-Path $OutDir 'summary.json'),
        $json + [Environment]::NewLine, (New-Object Text.UTF8Encoding($false)))
    $json
} finally {
    [Environment]::SetEnvironmentVariable('ECDLP_CUDA_PRECOMP_BLOCK_INV', $PreviousBlock, 'Process')
    [Environment]::SetEnvironmentVariable('ECDLP_CUDA_P96_SPECIAL', $PreviousSpecial, 'Process')
}
