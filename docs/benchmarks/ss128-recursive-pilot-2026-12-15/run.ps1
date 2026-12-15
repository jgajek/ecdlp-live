$ErrorActionPreference = 'Stop'
$root = 'C:\Users\jgaje\ecdlp-live-runtime'
$work = Join-Path $root 'nfs\ss128-recursive-pilot-2026-12-15'
$forest = Join-Path $work 'forest'
$binary = Join-Path $root 'v0.7.37-cpu\ecdlp-participant-v0.7.37-x86_64-pc-windows-msvc\ecdlp.exe'
$logs = Join-Path $root 'nfs\ss128-selected-qnext-2026-12-14\field-logs-large-q2'
$factor = Join-Path $root 'nfs\ss128-selected-grid65536\base-100k.json'
$generator = Join-Path $root 'nfs\ss128-cache-only-validation\forest\field-results\generator.json'
$beacon = Join-Path $root 'daily\state\jgajek\2026-12-15\beacon.json'
$proof = Join-Path $work 'proof.json'
$status = 99
try {
    foreach ($path in @($binary, $logs, $factor, $generator, $beacon)) {
        if (-not (Test-Path -LiteralPath $path)) { throw "Missing input: $path" }
    }
    if (Test-Path -LiteralPath $work) { throw "Workspace already exists: $work" }
    New-Item -ItemType Directory -Path $work | Out-Null
    Set-Content -LiteralPath (Join-Path $work 'phase.txt') -Value 'preparing'
    $args = @('sieve', 'prepare-descent', '--logs', $logs, '--factor-base', $factor, '--directory', $forest, '--max-nodes', '8', '--max-depth', '6', '--rows-per-node', '32', '--cofactor-work', '20000', '--threads', '16', '--seconds', '900')
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $p = Start-Process -FilePath $binary -ArgumentList $args -WindowStyle Hidden -Wait -PassThru -RedirectStandardOutput (Join-Path $work 'prepare-out.log') -RedirectStandardError (Join-Path $work 'prepare-err.log')
    $timer.Stop()
    Set-Content -LiteralPath (Join-Path $work 'prepare-ms.txt') -Value $timer.ElapsedMilliseconds
    if ($p.ExitCode -ne 0) { throw "Prepare exit: $($p.ExitCode)" }
    New-Item -ItemType Directory -Path (Join-Path $forest 'field-results') -Force | Out-Null
    Copy-Item -LiteralPath $generator -Destination (Join-Path $forest 'field-results\generator.json')
    Set-Content -LiteralPath (Join-Path $work 'phase.txt') -Value 'solving'
    $args = @('solve', '--curve', 'ss-128', '--handle', 'jgajek', '--date', '2026-12-15', '--beacon', $beacon, '--field-logs', $logs, '--sieve-descent', $forest, '--threads', '16', '--sieve-trials', '10000000', '--max-seconds', '1800', '--out', $proof)
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $p = Start-Process -FilePath $binary -ArgumentList $args -WindowStyle Hidden -Wait -PassThru -RedirectStandardOutput (Join-Path $work 'solve-out.log') -RedirectStandardError (Join-Path $work 'solve-err.log')
    $timer.Stop()
    Set-Content -LiteralPath (Join-Path $work 'solve-ms.txt') -Value $timer.ElapsedMilliseconds
    if ($p.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $proof)) { throw "Solve exit: $($p.ExitCode)" }
    Set-Content -LiteralPath (Join-Path $work 'phase.txt') -Value 'verifying'
    $p = Start-Process -FilePath $binary -ArgumentList @('verify', $proof) -WindowStyle Hidden -Wait -PassThru -RedirectStandardOutput (Join-Path $work 'verify-out.log') -RedirectStandardError (Join-Path $work 'verify-err.log')
    if ($p.ExitCode -ne 0) { throw "Verify exit: $($p.ExitCode)" }
    $status = 0
} catch {
    if (Test-Path -LiteralPath $work) { ($_ | Out-String) | Set-Content -LiteralPath (Join-Path $work 'error.txt') }
} finally {
    if (Test-Path -LiteralPath $work) {
        Set-Content -LiteralPath (Join-Path $work 'exit-code.txt') -Value $status
        Set-Content -LiteralPath (Join-Path $work 'phase.txt') -Value $(if ($status -eq 0) { 'complete' } else { 'failed' })
    }
}
exit $status
