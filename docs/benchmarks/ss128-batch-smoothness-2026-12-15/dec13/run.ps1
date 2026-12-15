$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Root = 'C:\Users\jgaje\ecdlp-live-runtime'
$Old = Join-Path $Root 'v0.7.37-cpu\ecdlp-participant-v0.7.37-x86_64-pc-windows-msvc\ecdlp.exe'
$New = Join-Path $Root 'dev-batch-smoothness\ecdlp.exe'
$Logs = Join-Path $Root 'nfs\ss128-selected-qnext-2026-12-14\field-logs-large-q2'
$Template = Join-Path $Root 'nfs\ss128-cache-only-validation\forest'
$Beacon = Join-Path $Root 'daily\state\jgajek\2026-12-13\beacon.json'
$Output = Join-Path $Root 'benchmarks\ss128-batch-pair-2026-12-13'
$Failure = Join-Path $Root 'ss128-batch-pair-2026-12-13.failure.log'
trap {
    Add-Content -LiteralPath $Failure -Value "$([datetime]::UtcNow.ToString('o')) $($_ | Out-String)"
    break
}
foreach ($path in @($Old, $New, $Logs, (Join-Path $Template 'forest.json'),
        (Join-Path $Template 'field-results\generator.json'), $Beacon)) {
    if (-not (Test-Path -LiteralPath $path)) { throw "Missing input: $path" }
}
if ((Get-FileHash -LiteralPath $Old -Algorithm SHA256).Hash -ne
    '3AF37E143534D69A21A19F5F315C07ADE72DAE72E722F0A3B3A88A72C7BC02BE' -or
    (Get-FileHash -LiteralPath $New -Algorithm SHA256).Hash -ne
    '31D4A407A9E73FE99FD4D206F71EF226149EC98DF2F448D2CA936327498B8E77' -or
    (Get-FileHash -LiteralPath (Join-Path $Template 'forest.json') -Algorithm SHA256).Hash -ne
    '4044073861BDADB0CC0E27D68515987592F7C63742F9AB6DB396A4EED6BEB96F' -or
    (Get-FileHash -LiteralPath (Join-Path $Template 'field-results\generator.json') -Algorithm SHA256).Hash -ne
    '23C5F097B18216D35B1C7938008EF51381AEA3E05A92D869D524F5D84CC2F56B') {
    throw 'Comparison input hash mismatch'
}
$BeaconData = Get-Content -Raw -LiteralPath $Beacon | ConvertFrom-Json
if ($BeaconData.round -ne 34772212) { throw 'Signed beacon round mismatch' }
if (Test-Path -LiteralPath $Output) { throw 'Comparison output already exists' }
New-Item -ItemType Directory -Path $Output | Out-Null
$Results = @()
foreach ($Variant in @(
        [pscustomobject]@{ Name = 'baseline'; Binary = $Old },
        [pscustomobject]@{ Name = 'batch'; Binary = $New }
    )) {
    $Other = @(Get-CimInstance Win32_Process -Filter "name = 'ecdlp.exe'" | Where-Object {
        ([string]$_.CommandLine).Contains(' solve ') -and
        ([string]$_.CommandLine).Contains('--curve ss-128')
    })
    if ($Other.Count -ne 0) { throw 'Another SS-128 solve is active' }
    $Dir = Join-Path $Output $Variant.Name
    $Forest = Join-Path $Dir 'forest'
    $Cache = Join-Path $Forest 'field-results'
    New-Item -ItemType Directory -Path $Cache -Force | Out-Null
    Copy-Item -LiteralPath (Join-Path $Template 'forest.json') -Destination (Join-Path $Forest 'forest.json')
    Copy-Item -LiteralPath (Join-Path $Template 'field-results\generator.json') -Destination (Join-Path $Cache 'generator.json')
    if (@(Get-ChildItem -LiteralPath $Cache -File).Count -ne 1) { throw 'Target cache is not empty' }
    $Proof = Join-Path $Dir 'proof.json'
    $Stdout = Join-Path $Dir 'stdout.log'
    $Stderr = Join-Path $Dir 'stderr.log'
    $Arguments = @(
        'solve', '--curve', 'ss-128', '--handle', 'jgajek', '--date', '2026-12-13',
        '--beacon', $Beacon, '--field-logs', $Logs, '--sieve-descent', $Forest,
        '--preload-field-logs', '--preload-seconds', '900', '--beacon-wait-seconds', '1800',
        '--threads', '16', '--max-seconds', '1500', '--sieve-trials', '10000000',
        '--out', $Proof
    )
    $Clock = [Diagnostics.Stopwatch]::StartNew()
    $Process = Start-Process -FilePath $Variant.Binary -ArgumentList $Arguments -WorkingDirectory $Dir -RedirectStandardOutput $Stdout -RedirectStandardError $Stderr -WindowStyle Hidden -PassThru -Wait
    $Clock.Stop()
    if ($Process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $Proof)) {
        throw "Signed SS-128 $($Variant.Name) solve failed (exit $($Process.ExitCode))"
    }
    & $Variant.Binary verify $Proof *> $null
    if ($LASTEXITCODE -ne 0) { throw "$($Variant.Name) proof failed verification" }
    $ProofData = Get-Content -Raw -LiteralPath $Proof | ConvertFrom-Json
    $Line = Get-Content -LiteralPath $Stderr | Where-Object { $_.StartsWith('Curve-log search: ') } | Select-Object -Last 1
    if (-not $Line) { throw 'Missing curve-log telemetry' }
    $Telemetry = $Line.Substring('Curve-log search: '.Length) | ConvertFrom-Json
    if ($ProofData.curve_id -ne 'ss-128' -or $ProofData.beacon.round -ne 34772212 -or
        $ProofData.threads -ne 16 -or $Telemetry.trials[0] -ne 0 -or
        $Telemetry.trials[1] -le 0) {
        throw 'Unexpected proof identity or cached target answer'
    }
    $Results += [pscustomobject]@{
        Variant = $Variant.Name
        BinarySha256 = (Get-FileHash -LiteralPath $Variant.Binary -Algorithm SHA256).Hash
        WallMs = $Clock.ElapsedMilliseconds
        ComputeMs = $ProofData.compute_ms
        Trials = $Telemetry.trials
        ProofSha256 = (Get-FileHash -LiteralPath $Proof -Algorithm SHA256).Hash
        Signature = $ProofData.signature_hex
        PublicKey = $ProofData.public_key_compressed
        Proof = $Proof
    }
    $Results | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $Output 'results.json') -Encoding UTF8
}
if ($Results[0].Signature -ne $Results[1].Signature -or
    $Results[0].PublicKey -ne $Results[1].PublicKey) {
    throw 'The two signed solves differ in target or signature'
}
