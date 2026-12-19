param([switch]$PlanOnly)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$root = 'C:\Users\jgaje\ecdlp-live-runtime'
$pair = Join-Path $root 'experiments\ss128-fractionfree-pair-2026-12-15'
$config = Get-Content -LiteralPath (Join-Path $root 'daily-ss128\daily-v0.7.37.json') -Raw | ConvertFrom-Json
$template = [string]$config.field_logs.'ss-128'.descent_directory
$logs = [string]$config.field_logs.'ss-128'.logs
$beacon = Join-Path $root 'daily\state\jgajek\2026-12-15\beacon.json'
$baseline = Join-Path $root 'experiments\ss128-profile-v0.7.56-2026-12-19\profile.exe'
$candidate = Join-Path $root 'experiments\ss128-fractionfree-v0.7.56-2026-12-19\candidate.exe'
$expected = @{
    baseline = '657a43c9f53b351dcbf84f3b46d9bca2c1c7e8f5e1b52eb889baa12177a32515'
    candidate = '0b04583746874d767b5b9aec8ecfb8fccb0c902df94872faa0e549391f16d427'
}
if ((Get-Content -LiteralPath $beacon -Raw | ConvertFrom-Json).round -ne 34829812) {
    throw 'Wrong December 15 signed beacon'
}
foreach ($case in @(@{Name='baseline'; Binary=$baseline}, @{Name='candidate'; Binary=$candidate})) {
    $hash = (Get-FileHash -LiteralPath $case.Binary -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($hash -ne $expected[$case.Name]) { throw "$($case.Name) binary hash mismatch" }
}
foreach ($input in @((Join-Path $template 'forest.json'),
        (Join-Path $template 'field-results\generator.json'), $logs)) {
    if (-not (Test-Path -LiteralPath $input)) { throw "Missing signed-pair input: $input" }
}
if ($PlanOnly) { 'PREFLIGHT=pass'; return }
if (Test-Path -LiteralPath $pair) { throw 'Second signed-pair directory already exists' }
$active = @(Get-CimInstance Win32_Process -Filter "Name = 'ecdlp.exe'" |
    Where-Object { $_.CommandLine -match 'solve --curve ss-128' })
if ($active.Count -ne 0) { throw 'Another SS-128 solve is active' }
New-Item -ItemType Directory -Path $pair | Out-Null
$env:ECDLP_PROFILE_QUARTIC = '1'
[Diagnostics.Process]::GetCurrentProcess().ProcessorAffinity = [IntPtr]65535
foreach ($case in @(@{Name='baseline'; Binary=$baseline}, @{Name='candidate'; Binary=$candidate})) {
    $dir = Join-Path $pair $case.Name
    $forest = Join-Path $dir 'forest'
    $cache = Join-Path $forest 'field-results'
    New-Item -ItemType Directory -Path $cache -Force | Out-Null
    Copy-Item -LiteralPath (Join-Path $template 'forest.json') -Destination $forest
    Copy-Item -LiteralPath (Join-Path $template 'field-results\generator.json') -Destination $cache
    if ((Get-FileHash -LiteralPath (Join-Path $forest 'forest.json') -Algorithm SHA256).Hash.ToLowerInvariant() -ne
        '4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f') {
        throw 'Forest manifest mismatch'
    }
    if ((Get-FileHash -LiteralPath (Join-Path $cache 'generator.json') -Algorithm SHA256).Hash.ToLowerInvariant() -ne
        '23c5f097b18216d35b1c7938008ef51381aea3e05a92d869d524f5d84cc2f56b') {
        throw 'Generator cache mismatch'
    }
    $proof = Join-Path $dir 'proof.json'
    $arguments = @('solve','--curve','ss-128','--handle','jgajek','--date','2026-12-15',
        '--beacon',$beacon,'--backend','auto','--field-logs',$logs,
        '--sieve-descent',$forest,'--preload-field-logs','--preload-seconds','300',
        '--beacon-wait-seconds','60','--threads','16','--max-seconds','1200',
        '--sieve-trials','10000000','--out',$proof)
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $process = Start-Process -FilePath $case.Binary -ArgumentList $arguments `
        -WorkingDirectory $dir -RedirectStandardOutput (Join-Path $dir 'stdout.log') `
        -RedirectStandardError (Join-Path $dir 'stderr.log') -WindowStyle Hidden -PassThru
    Write-Output "START=$($case.Name):$($process.Id)"
    $process.WaitForExit()
    $watch.Stop()
    if (-not (Test-Path -LiteralPath $proof)) { throw "$($case.Name) exited without proof" }
    & $candidate verify $proof | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "$($case.Name) proof failed verification" }
    $data = Get-Content -LiteralPath $proof -Raw | ConvertFrom-Json
    $line = Get-Content -LiteralPath (Join-Path $dir 'stderr.log') |
        Where-Object { $_.StartsWith('Curve-log search: ') } | Select-Object -Last 1
    $telemetry = $line.Substring('Curve-log search: '.Length) | ConvertFrom-Json
    Write-Output "COMPLETE=$($case.Name):$($data.compute_ms):$($telemetry.trials[1]):$($watch.ElapsedMilliseconds)"
}
