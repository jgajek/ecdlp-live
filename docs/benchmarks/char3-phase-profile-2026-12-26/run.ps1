[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Config,
    [Parameter(Mandatory = $true)][string]$ProfileBinary,
    [Parameter(Mandatory = $true)][string]$Beacon,
    [Parameter(Mandatory = $true)][string]$OutputRoot
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$settings = Get-Content -LiteralPath $Config -Raw | ConvertFrom-Json
$baseline = (Resolve-Path -LiteralPath $settings.binary).Path
$profile = (Resolve-Path -LiteralPath $ProfileBinary).Path
$entry = $settings.tables.'char3-163'
$table = (Resolve-Path -LiteralPath $entry.path).Path
$beacon = (Resolve-Path -LiteralPath $Beacon).Path
$profileSha = '4638412af0d04473d087b50fffa9a5d4cfd9986def4dd179f79b82394fd3c585'
if ((Get-FileHash -LiteralPath $profile -Algorithm SHA256).Hash.ToLowerInvariant() -ne $profileSha -or
    (Get-FileHash -LiteralPath $baseline -Algorithm SHA256).Hash -ne $settings.binary_sha256 -or
    (Get-FileHash -LiteralPath $table -Algorithm SHA256).Hash -ne $entry.sha256 -or
    (Get-FileHash -LiteralPath ($table + '.glog') -Algorithm SHA256).Hash -ne $entry.glog_sha256) {
    throw 'Profile binary or pinned control artifact hash mismatch'
}
$signed = Get-Content -LiteralPath $beacon -Raw | ConvertFrom-Json
if ([int64]$signed.round -ne 35146612) { throw 'Unexpected signed Dec 26 round' }
New-Item -ItemType Directory -Path $OutputRoot -Force | Out-Null
$rows = @()
$reference = $null
for ($i = 1; $i -le 3; $i++) {
    $name = 'trial-{0:00}' -f $i
    $dir = Join-Path $OutputRoot $name
    if (Test-Path -LiteralPath $dir) { throw "Existing trial: $dir" }
    New-Item -ItemType Directory -Path $dir | Out-Null
    $proofPath = Join-Path $dir 'proof.json'
    $stdoutPath = Join-Path $dir 'stdout.log'
    $arguments = @('solve', '--curve', 'char3-163', '--backend', 'auto',
        '--field-logs', ('"' + $table + '"'), '--handle', 'jgajek',
        '--threads', '32', '--date', '2026-12-26', '--preload-field-logs',
        '--beacon', ('"' + $beacon + '"'), '--out', ('"' + $proofPath + '"'))
    $process = Start-Process -FilePath $profile -ArgumentList $arguments `
        -WorkingDirectory $dir -RedirectStandardOutput $stdoutPath `
        -RedirectStandardError (Join-Path $dir 'stderr.log') -WindowStyle Hidden -PassThru
    if (-not $process.WaitForExit(600000)) { $process.Kill(); throw "Timed out: $name" }
    $process.Refresh()
    if ($null -ne $process.ExitCode -and $process.ExitCode -ne 0) {
        throw "Profile solve failed: $name exit=$($process.ExitCode)"
    }
    if (-not (Test-Path -LiteralPath $proofPath)) { throw "Missing proof: $name" }
    & $baseline verify $proofPath *> $null
    if ($LASTEXITCODE -ne 0) { throw "Native verification failed: $name" }
    $proof = Get-Content -LiteralPath $proofPath -Raw | ConvertFrom-Json
    if ($proof.curve_id -ne 'char3-163' -or $proof.handle -ne 'jgajek' -or
        [int64]$proof.beacon.round -ne 35146612 -or $proof.threads -ne 32) {
        throw "Proof identity mismatch: $name"
    }
    if ($null -eq $reference) { $reference = $proof }
    elseif ($proof.signature_hex -ne $reference.signature_hex -or
        $proof.public_key_compressed -ne $reference.public_key_compressed -or
        $proof.message -ne $reference.message -or
        $proof.beacon.randomness -ne $reference.beacon.randomness) {
        throw "Signed target mismatch: $name"
    }
    $stdout = Get-Content -LiteralPath $stdoutPath -Raw
    $l1 = [regex]::Match($stdout, '\[Layer 1\] CF split found in ([\d.]+)s \((\d+) trials, 32 threads, cost=(\d+)\)')
    $l23 = [regex]::Match($stdout, '\[Layer 2\+3\] Completed descent in ([\d.]+)s \(L2=([\d.]+)s/(\d+) ClassQ, L3=([\d.]+)s: deg4=(\d+), deg3=(\d+), deg2=(\d+) \[dir=(\d+), flip=(\d+), q27=(\d+)\], cache_hits=(\d+)\)')
    if (-not $l1.Success -or -not $l23.Success) { throw "Missing phase timing: $name" }
    $row = [pscustomobject]@{
        name = $name
        proof_sha256 = (Get-FileHash -LiteralPath $proofPath -Algorithm SHA256).Hash.ToLowerInvariant()
        stdout_sha256 = (Get-FileHash -LiteralPath $stdoutPath -Algorithm SHA256).Hash.ToLowerInvariant()
        binary_sha256 = $profileSha
        compute_ms = [int64]$proof.compute_ms
        layer1_s = [double]::Parse($l1.Groups[1].Value, [cultureinfo]::InvariantCulture)
        layer1_trials = [uint64]$l1.Groups[2].Value
        layer1_cost = [int]$l1.Groups[3].Value
        layer23_s = [double]::Parse($l23.Groups[1].Value, [cultureinfo]::InvariantCulture)
        layer2_s = [double]::Parse($l23.Groups[2].Value, [cultureinfo]::InvariantCulture)
        classq = [int]$l23.Groups[3].Value
        layer3_s = [double]::Parse($l23.Groups[4].Value, [cultureinfo]::InvariantCulture)
        deg4 = [int]$l23.Groups[5].Value
        deg3 = [int]$l23.Groups[6].Value
        deg2 = [int]$l23.Groups[7].Value
        deg2_direct = [int]$l23.Groups[8].Value
        deg2_flip = [int]$l23.Groups[9].Value
        deg2_q27 = [int]$l23.Groups[10].Value
        cache_hits = [int]$l23.Groups[11].Value
    }
    $rows += $row
    [IO.File]::WriteAllText((Join-Path $OutputRoot 'results.json'),
        ($rows | ConvertTo-Json -Depth 8), [Text.UTF8Encoding]::new($false))
    $row | ConvertTo-Json -Compress
}
