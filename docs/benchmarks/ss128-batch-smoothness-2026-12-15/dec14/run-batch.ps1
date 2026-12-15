$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Root = 'C:\Users\jgaje\ecdlp-live-runtime'
$Binary = Join-Path $Root 'dev-batch-smoothness\ecdlp.exe'
$Config = Join-Path $Root 'daily-ss128\daily-v0.7.37.json'
$Beacon = Join-Path $Root 'daily\state\jgajek\2026-12-14\beacon.json'
$Output = Join-Path $Root 'benchmarks\ss128-batch-smooth-2026-12-14'
$FailureLog = Join-Path $Root 'ss128-batch-smooth-2026-12-14.failure.log'
trap {
    Add-Content -LiteralPath $FailureLog -Value "$([datetime]::UtcNow.ToString('o')) $($_ | Out-String)"
    break
}
$Profile = Get-Content -Raw -LiteralPath $Config | ConvertFrom-Json
$Logs = $Profile.field_logs.'ss-128'.logs
$Template = $Profile.field_logs.'ss-128'.descent_directory
$Plan = Join-Path $Template 'forest.json'
$Generator = Join-Path $Template 'field-results\generator.json'
if ((& $Binary --version) -ne 'ecdlp 0.7.38' -or
    -not (Test-Path -LiteralPath $Logs) -or
    -not (Test-Path -LiteralPath $Plan) -or
    -not (Test-Path -LiteralPath $Generator) -or
    -not (Test-Path -LiteralPath $Beacon)) {
    throw 'Certified SS-128 comparison inputs are not staged'
}
if ((Get-FileHash -LiteralPath $Binary -Algorithm SHA256).Hash -ne
    '31D4A407A9E73FE99FD4D206F71EF226149EC98DF2F448D2CA936327498B8E77') {
    throw 'Experimental SS-128 executable hash mismatch'
}
if ((Get-FileHash -LiteralPath $Plan -Algorithm SHA256).Hash -ne
    '4044073861BDADB0CC0E27D68515987592F7C63742F9AB6DB396A4EED6BEB96F' -or
    (Get-FileHash -LiteralPath $Generator -Algorithm SHA256).Hash -ne
    '23C5F097B18216D35B1C7938008EF51381AEA3E05A92D869D524F5D84CC2F56B') {
    throw 'Clean forest template hash mismatch'
}
$BeaconData = Get-Content -Raw -LiteralPath $Beacon | ConvertFrom-Json
if ($BeaconData.round -ne 34801012) { throw 'Signed beacon round mismatch' }
if (Test-Path -LiteralPath $Output) { throw 'Benchmark output already exists' }
New-Item -ItemType Directory -Path $Output | Out-Null
$Results = @()
foreach ($Threads in @(16)) {
    $Other = @(Get-CimInstance Win32_Process -Filter "name = 'ecdlp.exe'" | Where-Object {
        ([string]$_.CommandLine).Contains(' solve ') -and
        ([string]$_.CommandLine).Contains('--curve ss-128')
    })
    if ($Other.Count -ne 0) { throw 'Another SS-128 solve is active' }
    $Dir = Join-Path $Output "t$Threads"
    $Forest = Join-Path $Dir 'forest'
    $Cache = Join-Path $Forest 'field-results'
    New-Item -ItemType Directory -Path $Cache -Force | Out-Null
    Copy-Item -LiteralPath $Plan -Destination (Join-Path $Forest 'forest.json')
    Copy-Item -LiteralPath $Generator -Destination (Join-Path $Cache 'generator.json')
    if (@(Get-ChildItem -LiteralPath $Cache -File).Count -ne 1) {
        throw 'Fresh forest contains a target answer before the solve'
    }
    $Proof = Join-Path $Dir 'ss-128-34801012-jgajek.json'
    $Stdout = Join-Path $Dir 'stdout.log'
    $Stderr = Join-Path $Dir 'stderr.log'
    $Arguments = @(
        'solve', '--curve', 'ss-128', '--handle', 'jgajek', '--date', '2026-12-14',
        '--beacon', $Beacon, '--field-logs', $Logs, '--sieve-descent', $Forest,
        '--preload-field-logs', '--preload-seconds', '900', '--beacon-wait-seconds', '1800',
        '--threads', "$Threads", '--max-seconds', '3600', '--sieve-trials', '10000000',
        '--out', $Proof
    )
    $Clock = [Diagnostics.Stopwatch]::StartNew()
    $Process = Start-Process -FilePath $Binary -ArgumentList $Arguments -WorkingDirectory $Dir -RedirectStandardOutput $Stdout -RedirectStandardError $Stderr -WindowStyle Hidden -PassThru -Wait
    $Clock.Stop()
    if ($Process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $Proof)) {
        throw "Signed SS-128 solve failed at $Threads threads (exit $($Process.ExitCode))"
    }
    & $Binary verify $Proof *> $null
    if ($LASTEXITCODE -ne 0) { throw "Proof failed verification at $Threads threads" }
    $ProofData = Get-Content -Raw -LiteralPath $Proof | ConvertFrom-Json
    $Line = Get-Content -LiteralPath $Stderr | Where-Object { $_.StartsWith('Curve-log search: ') } | Select-Object -Last 1
    if (-not $Line) { throw 'Missing curve-log telemetry' }
    $Telemetry = $Line.Substring('Curve-log search: '.Length) | ConvertFrom-Json
    if ($ProofData.curve_id -ne 'ss-128' -or $ProofData.beacon.round -ne 34801012 -or
        $ProofData.threads -ne $Threads -or $Telemetry.trials[0] -ne 0 -or
        $Telemetry.trials[1] -le 0) {
        throw 'Unexpected proof identity or cached target answer'
    }
    $Results += [pscustomobject]@{
        Threads = $Threads
        WallMs = $Clock.ElapsedMilliseconds
        ComputeMs = $ProofData.compute_ms
        Trials = $Telemetry.trials
        ProofSha256 = (Get-FileHash -LiteralPath $Proof -Algorithm SHA256).Hash
        Proof = $Proof
        Stdout = $Stdout
        Stderr = $Stderr
    }
    $Results | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $Output 'results.json') -Encoding UTF8
}
