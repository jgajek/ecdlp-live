param(
    [Parameter(Mandatory = $true)]
    [string]$Binary
)

$ErrorActionPreference = 'Stop'
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$root = Join-Path ([IO.Path]::GetFullPath($env:TEMP)) ('ecdlp-p96-special-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $root | Out-Null
function Prepare-Table([string]$Cache, [bool]$Special) {
    if ($Special) { $env:ECDLP_CUDA_P96_SPECIAL = '1' }
    else { Remove-Item Env:ECDLP_CUDA_P96_SPECIAL -ErrorAction SilentlyContinue }
    $stdout = Join-Path $root 'stdout.json'
    $stderr = Join-Path $root 'stderr.txt'
    $arguments = @('cuda-prepare-table', '--curve', 'ecdlp-96', '--table-cache', ('"' + $Cache + '"'),
        '--table-bits', '8', '--dp-bits', '8', '--gpu-threads', '4096', '--build-seconds', '60')
    $process = Start-Process -FilePath $Binary -ArgumentList $arguments `
        -RedirectStandardOutput $stdout -RedirectStandardError $stderr `
        -WindowStyle Hidden -PassThru -Wait
    if ($process.ExitCode -ne 0) {
        throw "P96 preparation failed ($Special): $((Get-Content -LiteralPath $stderr -Raw))"
    }
    $result = Get-Content -LiteralPath $stdout -Raw | ConvertFrom-Json
    if ($result.curve -ne 'ecdlp-96' -or !$result.cache_verified -or
        $result.stored_endpoints -ne 256 -or $result.table_slots -ne 512 -or
        $result.dp_bits -ne 8 -or $result.p96_special -ne $Special) {
        throw "Unexpected P96 result: $((Get-Content -LiteralPath $stdout -Raw))"
    }
    return $result
}

try {
    $generic = Join-Path $root 'generic.bin'
    $special = Join-Path $root 'special.bin'
    $genericBuild = Prepare-Table $generic $false
    if ($genericBuild.cache_loaded) { throw 'Generic fresh build unexpectedly loaded a cache' }
    $genericHash = (Get-FileHash -LiteralPath $generic -Algorithm SHA256).Hash
    $specialReload = Prepare-Table $generic $true
    if (!$specialReload.cache_loaded -or (Get-FileHash -LiteralPath $generic -Algorithm SHA256).Hash -ne $genericHash) {
        throw 'Specialized reload changed the generic table'
    }
    $specialBuild = Prepare-Table $special $true
    if ($specialBuild.cache_loaded) { throw 'Specialized fresh build unexpectedly loaded a cache' }
    $specialHash = (Get-FileHash -LiteralPath $special -Algorithm SHA256).Hash
    $genericReload = Prepare-Table $special $false
    if (!$genericReload.cache_loaded -or (Get-FileHash -LiteralPath $special -Algorithm SHA256).Hash -ne $specialHash) {
        throw 'Generic reload changed the specialized table'
    }
    [pscustomobject]@{
        curve = 'ecdlp-96'
        tiny_tables_built = 2
        cross_variant_reloads = 2
        sampled_rows_verified = $true
        generic_sha256 = $genericHash
        special_sha256 = $specialHash
    } | ConvertTo-Json -Depth 3
} finally {
    $tempRoot = [IO.Path]::GetFullPath($env:TEMP).TrimEnd('\') + '\'
    $target = [IO.Path]::GetFullPath($root)
    if (!$target.StartsWith($tempRoot, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Refusing cleanup outside temp directory: $target"
    }
    Remove-Item -LiteralPath $target -Recurse -Force
}
