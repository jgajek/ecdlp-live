$ErrorActionPreference = 'Stop'
$runtime = 'C:\Users\jgaje\ecdlp-live-runtime'
$experiment = Join-Path $runtime 'nfs\ss128-selected-qfourth-2026-12-23'
$binary = Join-Path $runtime 'v0.7.88-ss128-extension\ecdlp.exe'
$logs = Join-Path $runtime 'nfs\ss128-selected-qnext-2026-12-14\field-logs-large-q2'
$sourceForest = Join-Path $runtime 'benchmarks\ss128-p16-2026-12-19\forest'
$certificates = @{
    q3 = 'D:\ecdlp-public\ss128-qthird-log-extension-compact.json'
    q4 = (Join-Path $experiment 'qfourth-extension-full.json')
}
$expected = @{
    binary = '7554FC8231DBDAA62C936F5D370E8A53931B62117C69120DB4FD5574A29CFC4B'
    q3 = 'C240A0DC5C7E5FE385C845F87F2B46B99D63556EC24495E0B275B441CE7F6EF1'
    q4 = '6EDFE4D2301CAB78FFC87E923E2EB2D81C0F5C886710A2315BFF8BCDE40E6D27'
    forest = '4044073861BDADB0CC0E27D68515987592F7C63742F9AB6DB396A4EED6BEB96F'
    generator = '23C5F097B18216D35B1C7938008EF51381AEA3E05A92D869D524F5D84CC2F56B'
}
function Assert-Hash([string]$Path, [string]$Hash) {
    if (!(Test-Path -LiteralPath $Path -PathType Leaf)) { throw "Missing $Path" }
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $Hash) {
        throw "SHA-256 mismatch for $Path"
    }
}
Assert-Hash $binary $expected.binary
Assert-Hash $certificates.q3 $expected.q3
Assert-Hash $certificates.q4 $expected.q4
Assert-Hash (Join-Path $sourceForest 'forest.json') $expected.forest
Assert-Hash (Join-Path $sourceForest 'field-results\generator.json') $expected.generator
if (!(Test-Path -LiteralPath $logs -PathType Container)) { throw 'Missing certified base logs' }
if (([long]65535 -band [long][Diagnostics.Process]::GetCurrentProcess().ProcessorAffinity) -ne 65535) {
    throw 'P-core affinity mask unavailable'
}
$cases = @(
    @{ date = '2026-12-20'; variant = 'q3' },
    @{ date = '2026-12-20'; variant = 'q4' },
    @{ date = '2026-12-21'; variant = 'q4' },
    @{ date = '2026-12-21'; variant = 'q3' },
    @{ date = '2026-12-22'; variant = 'q3' },
    @{ date = '2026-12-22'; variant = 'q4' },
    @{ date = '2026-12-23'; variant = 'q4' },
    @{ date = '2026-12-23'; variant = 'q3' }
)
foreach ($case in $cases) {
    $date = $case.date
    $variant = $case.variant
    $dir = Join-Path $experiment "benchmark\$date\$variant"
    $forest = Join-Path $dir 'forest'
    $results = Join-Path $forest 'field-results'
    $proof = Join-Path $dir 'proof.json'
    $stdout = Join-Path $dir 'stdout.log'
    $stderr = Join-Path $dir 'stderr.log'
    $resultPath = Join-Path $dir 'result.json'
    $beacon = Join-Path $runtime "daily\state\jgajek\$date\beacon.json"
    if (!(Test-Path -LiteralPath $beacon -PathType Leaf)) { throw "Missing $beacon" }
    if (Test-Path -LiteralPath $resultPath) {
        Write-Output (Get-Content -LiteralPath $resultPath -Raw)
        continue
    }
    if (!(Test-Path -LiteralPath $proof)) {
        New-Item -ItemType Directory -Path $results -Force | Out-Null
        Copy-Item -LiteralPath (Join-Path $sourceForest 'forest.json') -Destination (Join-Path $forest 'forest.json')
        Copy-Item -LiteralPath (Join-Path $sourceForest 'field-results\generator.json') -Destination (Join-Path $results 'generator.json')
        $arguments = @('solve', '--curve', 'ss-128', '--handle', 'jgajek', '--date', $date,
            '--beacon', $beacon, '--field-logs', $logs, '--log-extension', $certificates[$variant],
            '--sieve-descent', $forest, '--preload-field-logs', '--preload-seconds', '900',
            '--beacon-wait-seconds', '60', '--threads', '16', '--sieve-trials', '10000000',
            '--max-seconds', '300', '--out', $proof)
        $started = [datetime]::UtcNow.ToString('o')
        $process = Start-Process -FilePath $binary -ArgumentList $arguments -WindowStyle Hidden `
            -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru
        $process.ProcessorAffinity = [IntPtr]65535
        if (!$process.WaitForExit(1200000)) { throw "Solve timed out: $date $variant PID $($process.Id)" }
        if (!(Test-Path -LiteralPath $proof)) { throw "Solve failed: $date $variant" }
    } else {
        if (!(Test-Path -LiteralPath $stdout) -or !(Test-Path -LiteralPath $stderr)) {
            throw "Unrecorded proof lacks logs: $proof"
        }
        $started = (Get-Item -LiteralPath $stderr).CreationTimeUtc.ToString('o')
    }
    & $binary verify $proof | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Invalid proof: $date $variant" }
    $data = Get-Content -LiteralPath $proof -Raw | ConvertFrom-Json
    $search = @(Get-Content -LiteralPath $stderr | Where-Object { $_.StartsWith('Curve-log search: ') })
    $extension = @(Get-Content -LiteralPath $stderr | Where-Object { $_.StartsWith('Field-log extension: ') })
    if ($search.Count -ne 1 -or $extension.Count -ne 1) { throw "Missing telemetry: $date $variant" }
    $searchData = $search[0].Substring('Curve-log search: '.Length) | ConvertFrom-Json
    $extensionData = $extension[0].Substring('Field-log extension: '.Length) | ConvertFrom-Json
    if ($searchData.field_logs_sha256 -ne '59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283') {
        throw "Wrong base logs: $date $variant"
    }
    $row = [ordered]@{
        date = $date
        variant = $variant
        started_utc = $started
        ended_utc = [datetime]::UtcNow.ToString('o')
        compute_ms = $data.compute_ms
        target_trials = $searchData.trials[1]
        extension_sha256 = $extensionData.sha256
        extension_logs = $extensionData.new_ideal_logs
        proof_sha256 = (Get-FileHash -LiteralPath $proof -Algorithm SHA256).Hash.ToLowerInvariant()
        stderr_sha256 = (Get-FileHash -LiteralPath $stderr -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    ($row | ConvertTo-Json -Compress) | Set-Content -LiteralPath $resultPath -Encoding Ascii
    Write-Output ($row | ConvertTo-Json -Compress)
}
