$ErrorActionPreference = 'Stop'
$runtime = 'C:\Users\jgaje\ecdlp-live-runtime'
$experiment = Join-Path $runtime 'nfs\ss128-selected-qfifth-2026-12-23'
$binary = Join-Path $runtime 'candidate-compact-output-2026-12-23\ecdlp-v2.exe'
$logs = Join-Path $runtime 'nfs\ss128-selected-qnext-2026-12-14\field-logs-large-q2'
$sourceForest = Join-Path $runtime 'benchmarks\ss128-p16-2026-12-19\forest'
$certificates = @{
    q5 = (Join-Path $experiment 'qfifth-extension-full.json')
    joined = (Join-Path $experiment 'qfifth-from-full-compact-v2.json')
}
$expected = @{
    binary = 'A5B369FC88644EE49C684D66717562BFE3BFD2D342634F5915788CE02E47D84F'
    q5 = '6F0AC4100B02F3C9E9E0D4F395FD9FE99D0553FCC86B312A658704EA083BF144'
    joined = '7D49579202466C1AFF0D920A0E3C599FDB762C8EC3FD1CC5D2FE4A11DE005640'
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
Assert-Hash $certificates.q5 $expected.q5
Assert-Hash $certificates.joined $expected.joined
Assert-Hash (Join-Path $sourceForest 'forest.json') $expected.forest
Assert-Hash (Join-Path $sourceForest 'field-results\generator.json') $expected.generator
if (!(Test-Path -LiteralPath $logs -PathType Container)) { throw 'Missing certified base logs' }
if (([long]65535 -band [long][Diagnostics.Process]::GetCurrentProcess().ProcessorAffinity) -ne 65535) {
    throw 'P-core affinity mask unavailable'
}
$cases = @(
    @{ date = '2026-12-20'; variant = 'q5' },
    @{ date = '2026-12-20'; variant = 'joined' },
    @{ date = '2026-12-21'; variant = 'joined' },
    @{ date = '2026-12-21'; variant = 'q5' },
    @{ date = '2026-12-22'; variant = 'q5' },
    @{ date = '2026-12-22'; variant = 'joined' },
    @{ date = '2026-12-23'; variant = 'joined' },
    @{ date = '2026-12-23'; variant = 'q5' }
)
foreach ($case in $cases) {
    $date = $case.date
    $variant = $case.variant
    $dir = Join-Path $experiment "joined-benchmark\$date\$variant"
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
