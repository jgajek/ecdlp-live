[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Config,
    [Parameter(Mandatory = $true)][string]$Beacon,
    [Parameter(Mandatory = $true)][string]$OutputRoot
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$settings = Get-Content -LiteralPath $Config -Raw | ConvertFrom-Json
$binary = (Resolve-Path -LiteralPath $settings.binary).Path
$entry = $settings.tables.'char3-163'
$table = (Resolve-Path -LiteralPath $entry.path).Path
$beacon = (Resolve-Path -LiteralPath $Beacon).Path
if ((Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash -ne $settings.binary_sha256 -or
    (Get-FileHash -LiteralPath $table -Algorithm SHA256).Hash -ne $entry.sha256 -or
    (Get-FileHash -LiteralPath ($table + '.glog') -Algorithm SHA256).Hash -ne $entry.glog_sha256) {
    throw 'Pinned binary or public table hash mismatch'
}
$signed = Get-Content -LiteralPath $beacon -Raw | ConvertFrom-Json
if ([int64]$signed.round -ne 35146612) { throw 'Unexpected signed Dec 26 round' }
$sequence = @('single32', 'race16', 'race16', 'single32', 'single32', 'race16')
New-Item -ItemType Directory -Path $OutputRoot -Force | Out-Null
$results = @()
$reference = $null
for ($i = 0; $i -lt $sequence.Count; $i++) {
    $mode = $sequence[$i]
    $name = ('trial-{0:00}-{1}' -f ($i + 1), $mode)
    $dir = Join-Path $OutputRoot $name
    if (Test-Path -LiteralPath $dir) { throw "Existing trial requires manual audit: $name" }
    New-Item -ItemType Directory -Path $dir | Out-Null
    $instances = if ($mode -eq 'race16') { 2 } else { 1 }
    $threads = if ($mode -eq 'race16') { 16 } else { 32 }
    $processes = @()
    $paths = @()
    $started = [datetime]::UtcNow
    for ($j = 1; $j -le $instances; $j++) {
        $proof = Join-Path $dir "proof-$j.json"
        $paths += $proof
        $arguments = @('solve', '--curve', 'char3-163', '--backend', 'auto',
            '--field-logs', ('"' + $table + '"'), '--handle', 'jgajek',
            '--threads', [string]$threads, '--date', '2026-12-26',
            '--preload-field-logs', '--beacon', ('"' + $beacon + '"'),
            '--out', ('"' + $proof + '"'))
        $processes += Start-Process -FilePath $binary -ArgumentList $arguments `
            -WorkingDirectory $dir -RedirectStandardOutput (Join-Path $dir "stdout-$j.log") `
            -RedirectStandardError (Join-Path $dir "stderr-$j.log") -WindowStyle Hidden -PassThru
    }
    foreach ($process in $processes) {
        if (-not $process.WaitForExit(600000)) {
            foreach ($running in $processes) { if (-not $running.HasExited) { $running.Kill() } }
            throw "Signed solve timed out: $name"
        }
        $process.Refresh()
        if ($null -ne $process.ExitCode -and $process.ExitCode -ne 0) {
            throw "Signed solve failed: $name exit=$($process.ExitCode)"
        }
    }
    $proofs = @()
    foreach ($proof in $paths) {
        if (-not (Test-Path -LiteralPath $proof)) { throw "Missing signed proof: $proof" }
        & $binary verify $proof *> $null
        if ($LASTEXITCODE -ne 0) { throw "Native verification failed: $proof" }
        $p = Get-Content -LiteralPath $proof -Raw | ConvertFrom-Json
        if ($p.curve_id -ne 'char3-163' -or $p.handle -ne 'jgajek' -or
            [int64]$p.beacon.round -ne 35146612 -or $p.threads -ne $threads -or
            $p.engine_revision -notmatch '\+char3-qpa-gevermann-') {
            throw "Signed proof identity mismatch: $proof"
        }
        if ($null -eq $reference) { $reference = $p }
        elseif ($p.signature_hex -ne $reference.signature_hex -or
            $p.public_key_compressed -ne $reference.public_key_compressed -or
            $p.message -ne $reference.message -or $p.beacon.randomness -ne $reference.beacon.randomness) {
            throw "Signed target mismatch: $proof"
        }
        $item = Get-Item -LiteralPath $proof
        $proofs += [pscustomobject]@{
            file = $item.Name
            proof_sha256 = (Get-FileHash -LiteralPath $proof -Algorithm SHA256).Hash.ToLowerInvariant()
            compute_ms = [int64]$p.compute_ms
            ready_wall_ms = [int64]($item.LastWriteTimeUtc - $started).TotalMilliseconds
        }
    }
    $row = [pscustomobject]@{
        name = $name
        mode = $mode
        threads_per_solver = $threads
        first_ready_wall_ms = ($proofs | Measure-Object -Property ready_wall_ms -Minimum).Minimum
        proofs = $proofs
        binary_sha256 = $settings.binary_sha256.ToLowerInvariant()
        round = 35146612
        date = '2026-12-26'
    }
    $results += $row
    [IO.File]::WriteAllText((Join-Path $OutputRoot 'results.json'),
        ($results | ConvertTo-Json -Depth 8), [Text.UTF8Encoding]::new($false))
    $row | ConvertTo-Json -Depth 8 -Compress
}
