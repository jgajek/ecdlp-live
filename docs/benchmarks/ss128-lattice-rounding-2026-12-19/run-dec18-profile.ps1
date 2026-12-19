param(
    [Parameter(Mandatory = $true)][string]$ExpectedSha256,
    [string]$RunName = 'ss128-cofactor-profile-signed-2026-12-18',
    [string]$BinaryName = 'ss128-cofactor-profile-v0.7.57-2026-12-18',
    [switch]$PlanOnly
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$root = 'C:\Users\jgaje\ecdlp-live-runtime'
$run = Join-Path (Join-Path $root 'experiments') $RunName
$binary = Join-Path (Join-Path (Join-Path $root 'experiments') $BinaryName) 'profile.exe'
$config = Get-Content -LiteralPath (Join-Path $root 'daily-ss128\daily-v0.7.37.json') -Raw | ConvertFrom-Json
$template = [string]$config.field_logs.'ss-128'.descent_directory
$logs = [string]$config.field_logs.'ss-128'.logs
$beacon = Join-Path $root 'daily\state\jgajek\2026-12-18\beacon.json'
if ((Get-Content -LiteralPath $beacon -Raw | ConvertFrom-Json).round -ne 34916212) {
    throw 'Wrong December 19 signed beacon'
}
if ((Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash.ToLowerInvariant() -ne
    $ExpectedSha256.ToLowerInvariant()) {
    throw 'Diagnostic binary hash mismatch'
}
foreach ($input in @((Join-Path $template 'forest.json'),
        (Join-Path $template 'field-results\generator.json'), $logs)) {
    if (-not (Test-Path -LiteralPath $input)) { throw "Missing signed-run input: $input" }
}
if ((Get-FileHash -LiteralPath (Join-Path $template 'forest.json') -Algorithm SHA256).Hash.ToLowerInvariant() -ne
    '4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f') {
    throw 'Forest manifest mismatch'
}
if ((Get-FileHash -LiteralPath (Join-Path $template 'field-results\generator.json') -Algorithm SHA256).Hash.ToLowerInvariant() -ne
    '23c5f097b18216d35b1c7938008ef51381aea3e05a92d869d524f5d84cc2f56b') {
    throw 'Generator cache mismatch'
}
if ($PlanOnly) { 'PREFLIGHT=pass'; return }
if (Test-Path -LiteralPath $run) { throw 'Signed profile directory already exists' }
$active = @(Get-CimInstance Win32_Process -Filter "Name = 'ecdlp.exe'" |
    Where-Object { $_.CommandLine -match 'solve --curve ss-128' })
if ($active.Count -ne 0) { throw 'Another SS-128 solve is active' }
$forest = Join-Path $run 'forest'
$cache = Join-Path $forest 'field-results'
New-Item -ItemType Directory -Path $cache -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $template 'forest.json') -Destination $forest
Copy-Item -LiteralPath (Join-Path $template 'field-results\generator.json') -Destination $cache
$env:ECDLP_PROFILE_QUARTIC = '1'
[Diagnostics.Process]::GetCurrentProcess().ProcessorAffinity = [IntPtr]65535
$proof = Join-Path $run 'proof.json'
$arguments = @('solve','--curve','ss-128','--handle','jgajek','--date','2026-12-18',
    '--beacon',$beacon,'--backend','auto','--field-logs',$logs,
    '--sieve-descent',$forest,'--preload-field-logs','--preload-seconds','300',
    '--beacon-wait-seconds','60','--threads','16','--max-seconds','1200',
    '--sieve-trials','10000000','--out',$proof)
$watch = [Diagnostics.Stopwatch]::StartNew()
$process = Start-Process -FilePath $binary -ArgumentList $arguments `
    -WorkingDirectory $run -RedirectStandardOutput (Join-Path $run 'stdout.log') `
    -RedirectStandardError (Join-Path $run 'stderr.log') -WindowStyle Hidden -PassThru
Write-Output "START=$($process.Id)"
$process.WaitForExit()
$watch.Stop()
if (-not (Test-Path -LiteralPath $proof)) { throw 'Diagnostic run exited without proof' }
& $binary verify $proof | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'Diagnostic proof failed verification' }
$data = Get-Content -LiteralPath $proof -Raw | ConvertFrom-Json
$stderr = Get-Content -LiteralPath (Join-Path $run 'stderr.log')
$line = $stderr | Where-Object { $_.StartsWith('Curve-log search: ') } | Select-Object -Last 1
$telemetry = $line.Substring('Curve-log search: '.Length) | ConvertFrom-Json
if (@($stderr | Where-Object { $_.StartsWith('Quartic cofactor profile: ') }).Count -ne 1) {
    throw 'Missing detailed cofactor profile'
}
Write-Output "COMPLETE=$($data.compute_ms):$($telemetry.trials[1]):$($watch.ElapsedMilliseconds)"

