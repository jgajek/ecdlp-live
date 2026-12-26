[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Config,
    [Parameter(Mandatory = $true)][string]$CandidateBinary,
    [Parameter(Mandatory = $true)][string]$Beacon,
    [Parameter(Mandatory = $true)][string]$OutputRoot,
    [string]$DateUtc = '2026-12-26',
    [int64]$ExpectedRound = 35146612,
    [switch]$Reverse
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$settings = Get-Content -LiteralPath $Config -Raw | ConvertFrom-Json
$baseline = (Resolve-Path -LiteralPath $settings.binary).Path
$candidate = (Resolve-Path -LiteralPath $CandidateBinary).Path
$entry = $settings.tables.'char3-163'
$table = (Resolve-Path -LiteralPath $entry.path).Path
$beacon = (Resolve-Path -LiteralPath $Beacon).Path
if ((Get-FileHash -LiteralPath $baseline -Algorithm SHA256).Hash -ne $settings.binary_sha256 -or
    (Get-FileHash -LiteralPath $table -Algorithm SHA256).Hash -ne $entry.sha256 -or
    (Get-FileHash -LiteralPath ($table + '.glog') -Algorithm SHA256).Hash -ne $entry.glog_sha256) {
    throw 'Pinned baseline or public table hash mismatch'
}
$candidateSha = (Get-FileHash -LiteralPath $candidate -Algorithm SHA256).Hash.ToLowerInvariant()
$signed = Get-Content -LiteralPath $beacon -Raw | ConvertFrom-Json
if ([int64]$signed.round -ne $ExpectedRound) { throw 'Unexpected signed round' }
$sequence = if ($Reverse) {
    @('candidate', 'baseline', 'baseline', 'candidate', 'candidate', 'baseline')
} else {
    @('baseline', 'candidate', 'candidate', 'baseline', 'baseline', 'candidate')
}
New-Item -ItemType Directory -Path $OutputRoot -Force | Out-Null
$results = @()
$reference = $null
for ($i = 0; $i -lt $sequence.Count; $i++) {
    $mode = $sequence[$i]
    $binary = if ($mode -eq 'baseline') { $baseline } else { $candidate }
    $name = 'trial-{0:00}-{1}' -f ($i + 1), $mode
    $dir = Join-Path $OutputRoot $name
    if (Test-Path -LiteralPath $dir) { throw "Existing trial: $dir" }
    New-Item -ItemType Directory -Path $dir | Out-Null
    $proofPath = Join-Path $dir 'proof.json'
    $stdoutPath = Join-Path $dir 'stdout.log'
    $stderrPath = Join-Path $dir 'stderr.log'
    $arguments = @('solve', '--curve', 'char3-163', '--backend', 'auto',
        '--field-logs', ('"' + $table + '"'), '--handle', 'jgajek',
        '--threads', '32', '--date', $DateUtc, '--preload-field-logs',
        '--beacon', ('"' + $beacon + '"'), '--out', ('"' + $proofPath + '"'))
    $started = [datetime]::UtcNow
    $process = Start-Process -FilePath $binary -ArgumentList $arguments `
        -WorkingDirectory $dir -RedirectStandardOutput $stdoutPath `
        -RedirectStandardError $stderrPath -WindowStyle Hidden -PassThru
    if (-not $process.WaitForExit(600000)) {
        $process.Kill()
        throw "Signed solve timed out: $name"
    }
    $process.Refresh()
    if ($null -ne $process.ExitCode -and $process.ExitCode -ne 0) {
        throw "Signed solve failed: $name exit=$($process.ExitCode)"
    }
    if (-not (Test-Path -LiteralPath $proofPath)) { throw "Missing signed proof: $name" }
    & $baseline verify $proofPath *> $null
    if ($LASTEXITCODE -ne 0) { throw "Native verification failed: $name" }
    $proof = Get-Content -LiteralPath $proofPath -Raw | ConvertFrom-Json
    if ($proof.curve_id -ne 'char3-163' -or $proof.handle -ne 'jgajek' -or
        [int64]$proof.beacon.round -ne $ExpectedRound -or $proof.threads -ne 32 -or
        $proof.engine_revision -notmatch '\+char3-qpa-gevermann-') {
        throw "Signed proof identity mismatch: $name"
    }
    if ($null -eq $reference) { $reference = $proof }
    elseif ($proof.signature_hex -ne $reference.signature_hex -or
        $proof.public_key_compressed -ne $reference.public_key_compressed -or
        $proof.message -ne $reference.message -or
        $proof.beacon.randomness -ne $reference.beacon.randomness) {
        throw "Signed target mismatch: $name"
    }
    $item = Get-Item -LiteralPath $proofPath
    $row = [pscustomobject]@{
        name = $name
        mode = $mode
        round = $ExpectedRound
        date = $DateUtc
        threads = 32
        binary_sha256 = (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash.ToLowerInvariant()
        proof_sha256 = (Get-FileHash -LiteralPath $proofPath -Algorithm SHA256).Hash.ToLowerInvariant()
        compute_ms = [int64]$proof.compute_ms
        ready_wall_ms = [int64]($item.LastWriteTimeUtc - $started).TotalMilliseconds
    }
    $results += $row
    [IO.File]::WriteAllText((Join-Path $OutputRoot 'results.json'),
        ($results | ConvertTo-Json -Depth 8), [Text.UTF8Encoding]::new($false))
    $row | ConvertTo-Json -Compress
}
if ((Get-FileHash -LiteralPath $candidate -Algorithm SHA256).Hash.ToLowerInvariant() -ne $candidateSha) {
    throw 'Candidate binary changed during the comparison'
}
