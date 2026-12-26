param(
    [Parameter(Mandatory = $true)][ValidatePattern('^2026-12-(20|21|22|23|24|25|26)$')][string]$Date,
    [Parameter(Mandatory = $true)][ValidateSet('8', '16', '40')][string]$Batch
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$runtime = 'C:\Users\jgaje\ecdlp-live-runtime'
$experiment = Join-Path $runtime 'experiments\ss128-cofactor-batch-2026-12-26'
$binary = Join-Path $experiment 'ecdlp.exe'
$sourceForest = Join-Path $runtime 'benchmarks\ss128-p16-2026-12-19\forest'
$logs = Join-Path $runtime 'nfs\ss128-selected-qnext-2026-12-14\field-logs-large-q2'
$extension = 'D:\ecdlp-public\ss128-qfourth-log-extension-minimal.json'
$beacon = Join-Path $runtime "daily\state\jgajek\$Date\beacon.json"
$dir = Join-Path $experiment "$Date\$Batch"
$forest = Join-Path $dir 'forest'
$results = Join-Path $forest 'field-results'
$proof = Join-Path $dir 'proof.json'
$stdout = Join-Path $dir 'stdout.log'
$stderr = Join-Path $dir 'stderr.log'
$resultPath = Join-Path $dir 'result.json'
$maxSeconds = if ([int]$Date.Substring(8) -lt 20) { 1200 } else { 300 }
function RequireHash([string]$Path, [string]$Expected) {
    $actual = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
    if ($actual -ne $Expected) { throw "SHA-256 mismatch: $Path" }
}
RequireHash $binary '41F5583A905DF9613D2D4754676462FCE447738ED6480F6A3F728A9378C79D87'
RequireHash $extension '64C59C852B44DBE95784169D16B82F9786E3EBCBBAD257C11F1917EB684111E8'
RequireHash (Join-Path $sourceForest 'forest.json') '4044073861BDADB0CC0E27D68515987592F7C63742F9AB6DB396A4EED6BEB96F'
RequireHash (Join-Path $sourceForest 'field-results\generator.json') '23C5F097B18216D35B1C7938008EF51381AEA3E05A92D869D524F5D84CC2F56B'
if (!(Test-Path -LiteralPath $logs -PathType Container) -or !(Test-Path -LiteralPath $beacon -PathType Leaf)) {
    throw 'Certified logs or signed beacon missing'
}
if (Test-Path -LiteralPath $resultPath) {
    Get-Content -LiteralPath $resultPath -Raw
    return
}
if (!(Test-Path -LiteralPath $proof)) {
    New-Item -ItemType Directory -Path $results -Force | Out-Null
    Copy-Item -LiteralPath (Join-Path $sourceForest 'forest.json') -Destination (Join-Path $forest 'forest.json')
    Copy-Item -LiteralPath (Join-Path $sourceForest 'field-results\generator.json') -Destination (Join-Path $results 'generator.json')
    $arguments = @('solve', '--curve', 'ss-128', '--handle', 'jgajek', '--date', $Date,
        '--beacon', $beacon, '--field-logs', $logs, '--log-extension', $extension,
        '--sieve-descent', $forest, '--preload-field-logs', '--preload-seconds', '900',
        '--beacon-wait-seconds', '60', '--threads', '16', '--sieve-trials', '10000000',
        '--max-seconds', [string]$maxSeconds, '--out', $proof)
    $env:ECDLP_PROFILE_QUARTIC = '1'
    $env:ECDLP_QUARTIC_CANDIDATES = '40'
    $env:ECDLP_QUARTIC_COFACTOR_BATCH = $Batch
    try {
        $process = Start-Process -FilePath $binary -ArgumentList $arguments -WindowStyle Hidden `
            -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru
        $process.ProcessorAffinity = [IntPtr]65535
        if (!$process.WaitForExit(($maxSeconds + 900) * 1000)) { throw "Solve timed out: $Date $Batch PID $($process.Id)" }
        $process.Refresh()
        # PowerShell 5.1 sometimes reports a null ExitCode for a completed
        # Start-Process handle. The newly written proof is checked below.
        if (($null -ne $process.ExitCode -and $process.ExitCode -ne 0) -or
            !(Test-Path -LiteralPath $proof)) {
            throw "Solve failed: $Date $Batch exit $($process.ExitCode)"
        }
    } finally {
        Remove-Item Env:ECDLP_QUARTIC_CANDIDATES -ErrorAction SilentlyContinue
        Remove-Item Env:ECDLP_QUARTIC_COFACTOR_BATCH -ErrorAction SilentlyContinue
        Remove-Item Env:ECDLP_PROFILE_QUARTIC -ErrorAction SilentlyContinue
    }
} elseif (!(Test-Path -LiteralPath $stdout) -or !(Test-Path -LiteralPath $stderr)) {
    throw 'Existing proof lacks captured solver logs'
}
& $binary verify $proof | Out-Null
if ($LASTEXITCODE -ne 0) { throw "Invalid proof: $Date $Batch" }
$data = Get-Content -LiteralPath $proof -Raw | ConvertFrom-Json
$search = @(Get-Content -LiteralPath $stderr | Where-Object { $_.StartsWith('Curve-log search: ') })
$phase = @(Get-Content -LiteralPath $stderr | Where-Object { $_.StartsWith('Quartic phase profile: ') })
$cofactor = @(Get-Content -LiteralPath $stderr | Where-Object { $_.StartsWith('Quartic cofactor profile: ') })
if ($search.Count -ne 1 -or $phase.Count -ne 1 -or $cofactor.Count -ne 1) {
    throw "Missing solve profile: $Date $Batch"
}
$s = $search[0].Substring('Curve-log search: '.Length) | ConvertFrom-Json
$p = $phase[0].Substring('Quartic phase profile: '.Length) | ConvertFrom-Json
$c = $cofactor[0].Substring('Quartic cofactor profile: '.Length) | ConvertFrom-Json
$row = [ordered]@{
    date = $Date
    batch = $Batch
    compute_ms = $data.compute_ms
    target_trials = $s.trials[1]
    completed_families = $p.completed_families
    candidate_norms = $c.candidate_norms
    basis_ns = $p.basis_ns
    cofactor_ns = $p.cofactors_ns
    proof_sha256 = (Get-FileHash -LiteralPath $proof -Algorithm SHA256).Hash.ToLowerInvariant()
    stderr_sha256 = (Get-FileHash -LiteralPath $stderr -Algorithm SHA256).Hash.ToLowerInvariant()
}
($row | ConvertTo-Json -Compress) | Set-Content -LiteralPath $resultPath -Encoding Ascii
Write-Output ($row | ConvertTo-Json -Compress)
