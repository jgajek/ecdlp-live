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
$table = (Resolve-Path -LiteralPath $settings.tables.'char3-163'.path).Path
$beacon = (Resolve-Path -LiteralPath $Beacon).Path
if ((Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash -ne $settings.binary_sha256 -or
    (Get-FileHash -LiteralPath $table -Algorithm SHA256).Hash -ne
        $settings.tables.'char3-163'.sha256 -or
    (Get-FileHash -LiteralPath ($table + '.glog') -Algorithm SHA256).Hash -ne
        $settings.tables.'char3-163'.glog_sha256) {
    throw 'Pinned binary or public table hash mismatch'
}
$signed = Get-Content -LiteralPath $beacon -Raw | ConvertFrom-Json
if ([long]$signed.round -ne 35146612) { throw 'Unexpected signed Dec 26 round' }
$date = '2026-12-26'
$handle = 'jgajek'
$sequence = @(16, 24, 32, 32, 24, 16, 24, 16, 32)
New-Item -ItemType Directory -Path $OutputRoot -Force | Out-Null
$results = @()
$reference = $null
for ($index = 0; $index -lt $sequence.Count; $index++) {
    $threads = $sequence[$index]
    $name = ('trial-{0:00}-t{1}' -f ($index + 1), $threads)
    $dir = Join-Path $OutputRoot $name
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    $proof = Join-Path $dir 'proof.json'
    $stdout = Join-Path $dir 'stdout.log'
    $stderr = Join-Path $dir 'stderr.log'
    $result = Join-Path $dir 'result.json'
    if (Test-Path -LiteralPath $result) {
        throw "Existing result requires manual audit before replay: $name"
    }
    if (Test-Path -LiteralPath $proof) {
        throw "Existing proof requires manual recovery: $name"
    }
    $arguments = @('solve', '--curve', 'char3-163', '--backend', 'auto',
        '--field-logs', ('"' + $table + '"'), '--handle', $handle,
        '--threads', [string]$threads, '--date', $date,
        '--preload-field-logs', '--beacon', ('"' + $beacon + '"'),
        '--out', ('"' + $proof + '"'))
    $started = [datetime]::UtcNow
    $process = Start-Process -FilePath $binary -ArgumentList $arguments `
        -WorkingDirectory $dir -RedirectStandardOutput $stdout `
        -RedirectStandardError $stderr -WindowStyle Hidden -PassThru
    if (-not $process.WaitForExit(600000)) {
        $process.Kill()
        throw "Signed solve timed out: $name"
    }
    $process.Refresh()
    $ended = [datetime]::UtcNow
    if (($null -ne $process.ExitCode -and $process.ExitCode -ne 0) -or
        -not (Test-Path -LiteralPath $proof)) {
        throw "Signed solve failed: $name exit=$($process.ExitCode)"
    }
    & $binary verify $proof | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Native proof verification failed: $name" }
    $p = Get-Content -LiteralPath $proof -Raw | ConvertFrom-Json
    if ($p.curve_id -ne 'char3-163' -or $p.handle -ne $handle -or
        [long]$p.beacon.round -ne 35146612) {
        throw "Signed target identity mismatch: $name"
    }
    if ($null -eq $reference) {
        $reference = $p
    } elseif ($p.signature_hex -ne $reference.signature_hex -or
        $p.public_key_compressed -ne $reference.public_key_compressed -or
        $p.message -ne $reference.message) {
        throw "Proof differs from first signed target: $name"
    }
    $row = [ordered]@{
        name = $name
        threads = $threads
        compute_ms = [long]$p.compute_ms
        process_wall_ms = [long]($ended - $started).TotalMilliseconds
        proof_sha256 = (Get-FileHash -LiteralPath $proof -Algorithm SHA256).Hash.ToLowerInvariant()
        stderr_sha256 = (Get-FileHash -LiteralPath $stderr -Algorithm SHA256).Hash.ToLowerInvariant()
        binary_sha256 = $settings.binary_sha256.ToLowerInvariant()
        date = $date
        round = [long]$p.beacon.round
    }
    $row | ConvertTo-Json -Compress | Set-Content -LiteralPath $result -Encoding Ascii
    $results += [pscustomobject]$row
    $results | ConvertTo-Json -Depth 3 | Set-Content `
        -LiteralPath (Join-Path $OutputRoot 'results.json') -Encoding Ascii
    $row | ConvertTo-Json -Compress
}
