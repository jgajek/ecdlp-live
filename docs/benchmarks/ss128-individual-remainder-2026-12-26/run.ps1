[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][ValidateSet('2026-12-22', '2026-12-24')][string]$Date,
    [Parameter(Mandatory = $true)][ValidateSet('batch', 'individual')][string]$Mode,
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$ExpectedHash
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$runtime = 'C:\Users\jgaje\ecdlp-live-runtime'
$sourceForest = Join-Path $runtime 'benchmarks\ss128-p16-2026-12-19\forest'
$logs = Join-Path $runtime 'nfs\ss128-selected-qnext-2026-12-14\field-logs-large-q2'
$extension = 'D:\ecdlp-public\ss128-qfourth-log-extension-minimal.json'
$beacon = Join-Path $runtime "daily\state\jgajek\$Date\beacon.json"
$baseline = Join-Path $runtime "experiments\ss128-cofactor-batch-2026-12-26\$Date\16\proof.json"
$dir = Join-Path $runtime "experiments\ss128-individual-remainder-2026-12-26\$Date\$Mode"
$forest = Join-Path $dir 'forest'
$results = Join-Path $forest 'field-results'
$proof = Join-Path $dir 'proof.json'
$stdout = Join-Path $dir 'stdout.log'
$stderr = Join-Path $dir 'stderr.log'
$result = Join-Path $dir 'result.json'
function RequireHash([string]$Path, [string]$Expected) {
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $Expected) {
        throw "SHA-256 mismatch: $Path"
    }
}
$Binary = (Resolve-Path -LiteralPath $Binary).Path
RequireHash $Binary $ExpectedHash
RequireHash $extension '64C59C852B44DBE95784169D16B82F9786E3EBCBBAD257C11F1917EB684111E8'
RequireHash (Join-Path $sourceForest 'forest.json') '4044073861BDADB0CC0E27D68515987592F7C63742F9AB6DB396A4EED6BEB96F'
RequireHash (Join-Path $sourceForest 'field-results\generator.json') '23C5F097B18216D35B1C7938008EF51381AEA3E05A92D869D524F5D84CC2F56B'
foreach ($path in @($logs, $beacon, $baseline)) {
    if (-not (Test-Path -LiteralPath $path)) { throw "Missing signed input: $path" }
}
if (Test-Path -LiteralPath $result) {
    Get-Content -LiteralPath $result -Raw
    return
}
if (Test-Path -LiteralPath $proof) { throw 'Existing experimental proof needs manual recovery' }
New-Item -ItemType Directory -Path $results -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $sourceForest 'forest.json') -Destination (Join-Path $forest 'forest.json')
Copy-Item -LiteralPath (Join-Path $sourceForest 'field-results\generator.json') -Destination (Join-Path $results 'generator.json')
$arguments = @('solve', '--curve', 'ss-128', '--handle', 'jgajek', '--date', $Date,
    '--beacon', $beacon, '--field-logs', $logs, '--log-extension', $extension,
    '--sieve-descent', $forest, '--preload-field-logs', '--preload-seconds', '900',
    '--beacon-wait-seconds', '60', '--threads', '16', '--sieve-trials', '10000000',
    '--max-seconds', '300', '--out', $proof)
$env:ECDLP_PROFILE_QUARTIC = '1'
$env:ECDLP_QUARTIC_CANDIDATES = '40'
$env:ECDLP_QUARTIC_COFACTOR_BATCH = '16'
$env:ECDLP_QUARTIC_INDIVIDUAL_COFACTORS = if ($Mode -eq 'individual') { '1' } else { '0' }
try {
    $process = Start-Process -FilePath $Binary -ArgumentList $arguments -WindowStyle Hidden `
        -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru
    $process.ProcessorAffinity = [IntPtr]65535
    if (-not $process.WaitForExit(1200000)) { throw "Solve timed out: $Date $Mode PID $($process.Id)" }
    $process.Refresh()
    if (($null -ne $process.ExitCode -and $process.ExitCode -ne 0) -or
        -not (Test-Path -LiteralPath $proof)) {
        throw "Solve failed: $Date $Mode exit $($process.ExitCode)"
    }
} finally {
    Remove-Item Env:ECDLP_PROFILE_QUARTIC,Env:ECDLP_QUARTIC_CANDIDATES,Env:ECDLP_QUARTIC_COFACTOR_BATCH,Env:ECDLP_QUARTIC_INDIVIDUAL_COFACTORS -ErrorAction SilentlyContinue
}
& $Binary verify $proof | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'Native proof verification failed' }
$data = Get-Content -LiteralPath $proof -Raw | ConvertFrom-Json
$control = Get-Content -LiteralPath $baseline -Raw | ConvertFrom-Json
if ($data.signature_hex -ne $control.signature_hex -or
    $data.public_key_compressed -ne $control.public_key_compressed -or
    $data.beacon.round -ne $control.beacon.round) {
    throw 'Experimental proof differs from established signed target'
}
$lines = Get-Content -LiteralPath $stderr
$search = @($lines | Where-Object { $_.StartsWith('Curve-log search: ') })
$phase = @($lines | Where-Object { $_.StartsWith('Quartic phase profile: ') })
if ($search.Count -ne 1 -or $phase.Count -ne 1) { throw 'Missing complete solve profile' }
$s = $search[0].Substring('Curve-log search: '.Length) | ConvertFrom-Json
$p = $phase[0].Substring('Quartic phase profile: '.Length) | ConvertFrom-Json
$row = [ordered]@{
    date = $Date
    mode = $Mode
    compute_ms = $data.compute_ms
    target_trials = $s.trials[1]
    completed_families = $p.completed_families
    basis_ns = $p.basis_ns
    cofactor_ns = $p.cofactors_ns
    proof_sha256 = (Get-FileHash -LiteralPath $proof -Algorithm SHA256).Hash.ToLowerInvariant()
    stderr_sha256 = (Get-FileHash -LiteralPath $stderr -Algorithm SHA256).Hash.ToLowerInvariant()
    executable_sha256 = $ExpectedHash.ToLowerInvariant()
}
$row | ConvertTo-Json -Compress | Set-Content -LiteralPath $result -Encoding Ascii
$row | ConvertTo-Json -Compress
