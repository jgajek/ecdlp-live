param(
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$ExpectedBinarySha256
)
$ErrorActionPreference = 'Stop'
$runtime = 'C:\Users\jgaje\ecdlp-live-runtime'
$experiment = Join-Path $runtime 'experiments\ss128-full-candidates-2026-12-24'
$logs = Join-Path $runtime 'nfs\ss128-selected-qnext-2026-12-14\field-logs-large-q2'
$extension = 'D:\ecdlp-public\ss128-qfourth-log-extension-minimal.json'
$sourceForest = Join-Path $runtime 'benchmarks\ss128-p16-2026-12-19\forest'
if ((Get-FileHash -LiteralPath $Binary -Algorithm SHA256).Hash -ne $ExpectedBinarySha256) {
    throw 'Solver binary hash mismatch'
}
if ((Get-FileHash -LiteralPath $extension -Algorithm SHA256).Hash -ne '64C59C852B44DBE95784169D16B82F9786E3EBCBBAD257C11F1917EB684111E8') {
    throw 'Field-log extension hash mismatch'
}
if ((Get-FileHash -LiteralPath (Join-Path $sourceForest 'forest.json') -Algorithm SHA256).Hash -ne '4044073861BDADB0CC0E27D68515987592F7C63742F9AB6DB396A4EED6BEB96F') {
    throw 'Source forest hash mismatch'
}
if ((Get-FileHash -LiteralPath (Join-Path $sourceForest 'field-results\generator.json') -Algorithm SHA256).Hash -ne '23C5F097B18216D35B1C7938008EF51381AEA3E05A92D869D524F5D84CC2F56B') {
    throw 'Source generator hash mismatch'
}
if (!(Test-Path -LiteralPath $logs -PathType Container)) { throw 'Missing certified field logs' }
$cases = @(
    @{ date = '2026-12-20'; variant = 'baseline' },
    @{ date = '2026-12-20'; variant = 'full' },
    @{ date = '2026-12-21'; variant = 'full' },
    @{ date = '2026-12-21'; variant = 'baseline' },
    @{ date = '2026-12-22'; variant = 'baseline' },
    @{ date = '2026-12-22'; variant = 'full' },
    @{ date = '2026-12-23'; variant = 'full' },
    @{ date = '2026-12-23'; variant = 'baseline' },
    @{ date = '2026-12-24'; variant = 'baseline' },
    @{ date = '2026-12-24'; variant = 'full' }
)
foreach ($case in $cases) {
    $date = $case.date
    $variant = $case.variant
    $dir = Join-Path $experiment "$date\$variant"
    $forest = Join-Path $dir 'forest'
    $results = Join-Path $forest 'field-results'
    $proof = Join-Path $dir 'proof.json'
    $stdout = Join-Path $dir 'stdout.log'
    $stderr = Join-Path $dir 'stderr.log'
    $resultPath = Join-Path $dir 'result.json'
    $beacon = Join-Path $runtime "daily\state\jgajek\$date\beacon.json"
    if (!(Test-Path -LiteralPath $beacon -PathType Leaf)) { throw "Missing beacon $date" }
    if (Test-Path -LiteralPath $resultPath) {
        Get-Content -LiteralPath $resultPath -Raw
        continue
    }
    if (!(Test-Path -LiteralPath $proof)) {
        New-Item -ItemType Directory -Path $results -Force | Out-Null
        Copy-Item -LiteralPath (Join-Path $sourceForest 'forest.json') -Destination (Join-Path $forest 'forest.json')
        Copy-Item -LiteralPath (Join-Path $sourceForest 'field-results\generator.json') -Destination (Join-Path $results 'generator.json')
        $arguments = @('solve', '--curve', 'ss-128', '--handle', 'jgajek', '--date', $date,
            '--beacon', $beacon, '--field-logs', $logs, '--log-extension', $extension,
            '--sieve-descent', $forest, '--preload-field-logs', '--preload-seconds', '900',
            '--beacon-wait-seconds', '60', '--threads', '16', '--sieve-trials', '10000000',
            '--max-seconds', '300', '--out', $proof)
        $env:ECDLP_PROFILE_QUARTIC = '1'
        if ($variant -eq 'full') { $env:ECDLP_QUARTIC_FULL_CANDIDATES = '1' }
        else { Remove-Item Env:ECDLP_QUARTIC_FULL_CANDIDATES -ErrorAction SilentlyContinue }
        try {
            $process = Start-Process -FilePath $Binary -ArgumentList $arguments -WindowStyle Hidden `
                -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru
            $process.ProcessorAffinity = [IntPtr]65535
            if (!$process.WaitForExit(1200000)) { throw "Solve timed out: $date $variant PID $($process.Id)" }
            if (!(Test-Path -LiteralPath $proof)) { throw "Solve failed: $date $variant" }
        } finally {
            Remove-Item Env:ECDLP_QUARTIC_FULL_CANDIDATES -ErrorAction SilentlyContinue
            Remove-Item Env:ECDLP_PROFILE_QUARTIC -ErrorAction SilentlyContinue
        }
    } elseif (!(Test-Path -LiteralPath $stdout) -or !(Test-Path -LiteralPath $stderr)) {
        throw "Unrecorded proof lacks logs: $date $variant"
    }
    & $Binary verify $proof | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Invalid proof: $date $variant" }
    $data = Get-Content -LiteralPath $proof -Raw | ConvertFrom-Json
    $search = @(Get-Content -LiteralPath $stderr | Where-Object { $_.StartsWith('Curve-log search: ') })
    $phase = @(Get-Content -LiteralPath $stderr | Where-Object { $_.StartsWith('Quartic phase profile: ') })
    $cofactor = @(Get-Content -LiteralPath $stderr | Where-Object { $_.StartsWith('Quartic cofactor profile: ') })
    if ($search.Count -ne 1 -or $phase.Count -ne 1 -or $cofactor.Count -ne 1) {
        throw "Missing telemetry: $date $variant"
    }
    $s = $search[0].Substring('Curve-log search: '.Length) | ConvertFrom-Json
    $p = $phase[0].Substring('Quartic phase profile: '.Length) | ConvertFrom-Json
    $c = $cofactor[0].Substring('Quartic cofactor profile: '.Length) | ConvertFrom-Json
    $row = [ordered]@{
        date = $date
        variant = $variant
        compute_ms = $data.compute_ms
        target_trials = $s.trials[1]
        basis_ns = $p.basis_ns
        cofactor_ns = $p.cofactors_ns
        completed_families = $p.completed_families
        candidate_norms = $c.candidate_norms
        proof_sha256 = (Get-FileHash -LiteralPath $proof -Algorithm SHA256).Hash.ToLowerInvariant()
        stderr_sha256 = (Get-FileHash -LiteralPath $stderr -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    ($row | ConvertTo-Json -Compress) | Set-Content -LiteralPath $resultPath -Encoding Ascii
    Write-Output ($row | ConvertTo-Json -Compress)
}
