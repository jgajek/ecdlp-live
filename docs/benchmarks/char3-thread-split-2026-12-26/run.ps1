[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Config,
    [Parameter(Mandatory = $true)][string]$Beacon,
    [Parameter(Mandatory = $true)][string]$OutputRoot
)
$ErrorActionPreference = 'Stop'
$settings = Get-Content -LiteralPath $Config -Raw | ConvertFrom-Json
$binary = (Resolve-Path -LiteralPath $settings.binary).Path
if ((Get-FileHash $binary -Algorithm SHA256).Hash -ne $settings.binary_sha256) {
    throw 'Pinned binary hash mismatch'
}
foreach ($curve in @('char3-97', 'char3-163')) {
    $table = $settings.tables.$curve
    if ((Get-FileHash $table.path -Algorithm SHA256).Hash -ne $table.sha256 -or
        (Get-FileHash ($table.path + '.glog') -Algorithm SHA256).Hash -ne $table.glog_sha256) {
        throw "Pinned $curve factor-base hash mismatch"
    }
}
$beacon = (Resolve-Path -LiteralPath $Beacon).Path
$signed = Get-Content -LiteralPath $beacon -Raw | ConvertFrom-Json
$round = [long]$signed.round
$date = '2026-12-26'
$handle = 'jgajek'
$cases = @(
    [pscustomobject]@{ name = 'control-a'; threads97 = 16; threads163 = 16 },
    [pscustomobject]@{ name = '8-24-a'; threads97 = 8; threads163 = 24 },
    [pscustomobject]@{ name = '8-24-b'; threads97 = 8; threads163 = 24 },
    [pscustomobject]@{ name = '8-24-c'; threads97 = 8; threads163 = 24 },
    [pscustomobject]@{ name = 'control-b'; threads97 = 16; threads163 = 16 }
)
New-Item -ItemType Directory -Force -Path $OutputRoot | Out-Null
$results = @()
foreach ($case in $cases) {
    $dir = Join-Path $OutputRoot $case.name
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $processes = @{}
    $started = @{}
    foreach ($curve in @('char3-163', 'char3-97')) {
        $proof = Join-Path $dir "$curve-$round-$handle.json"
        $threads = if ($curve -eq 'char3-97') { $case.threads97 } else { $case.threads163 }
        $arguments = @('solve', '--curve', $curve, '--backend', 'auto',
            '--field-logs', ('"' + $settings.tables.$curve.path + '"'),
            '--handle', $handle, '--threads', [string]$threads, '--date', $date,
            '--preload-field-logs', '--beacon', ('"' + $beacon + '"'),
            '--out', ('"' + $proof + '"'))
        $started[$curve] = [datetime]::UtcNow
        $processes[$curve] = Start-Process -FilePath $binary -ArgumentList $arguments `
            -WorkingDirectory $dir -RedirectStandardOutput (Join-Path $dir "$curve.stdout.log") `
            -RedirectStandardError (Join-Path $dir "$curve.stderr.log") `
            -WindowStyle Hidden -PassThru
    }
    foreach ($curve in @('char3-97', 'char3-163')) {
        $processes[$curve].WaitForExit()
        $exited = [datetime]::UtcNow
        $proof = Join-Path $dir "$curve-$round-$handle.json"
        $threads = if ($curve -eq 'char3-97') { $case.threads97 } else { $case.threads163 }
        if (-not (Test-Path -LiteralPath $proof)) {
            throw "$($case.name) $curve produced no proof; inspect $(Join-Path $dir "$curve.stderr.log")"
        }
        & $binary verify $proof *> $null
        if ($LASTEXITCODE -ne 0) { throw "$($case.name) $curve failed native proof verification" }
        $p = Get-Content -LiteralPath $proof -Raw | ConvertFrom-Json
        if ($p.curve_id -ne $curve -or $p.handle -ne $handle -or
            [long]$p.beacon.round -ne $round) {
            throw "$($case.name) $curve proof identity mismatch"
        }
        $results += [pscustomobject]@{
            case = $case.name
            curve = $curve
            threads = $threads
            compute_ms = [long]$p.compute_ms
            process_wall_ms = [long]($exited - $started[$curve]).TotalMilliseconds
            proof = $proof
        }
    }
    $results | ConvertTo-Json -Compress -Depth 3 |
        Set-Content -LiteralPath (Join-Path $OutputRoot 'results.json')
}
$results | ConvertTo-Json -Compress -Depth 3
