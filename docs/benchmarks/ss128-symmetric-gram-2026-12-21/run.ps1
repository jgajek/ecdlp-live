# Four original signed SS-128 solves using one exact binary and fresh forests.
# The baseline and symmetric Gram variants reverse order across two targets.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Binary,
    [Parameter(Mandatory)][string]$ExpectedHash,
    [string]$RuntimeRoot = 'C:\Users\jgaje\ecdlp-live-runtime',
    [switch]$PlanOnly
)

$ErrorActionPreference = 'Stop'
$experiment = Join-Path $RuntimeRoot 'experiments\ss128-symmetric-gram-2026-12-21'
$sourceForest = Join-Path $RuntimeRoot 'benchmarks\ss128-p16-2026-12-19\forest'
$config = Join-Path $RuntimeRoot 'daily-ss128\daily-v0.7.37.json'
$settings = Get-Content -Raw -LiteralPath $config | ConvertFrom-Json
$logs = [string]$settings.field_logs.'ss-128'.logs
$cases = @(
    [pscustomobject]@{ date = '2026-12-20'; name = 'baseline'; symmetric = '0' },
    [pscustomobject]@{ date = '2026-12-20'; name = 'symmetric'; symmetric = '1' },
    [pscustomobject]@{ date = '2026-12-21'; name = 'symmetric'; symmetric = '1' },
    [pscustomobject]@{ date = '2026-12-21'; name = 'baseline'; symmetric = '0' }
)

function Assert-Hash([string]$Path, [string]$Expected) {
    if (!(Test-Path -LiteralPath $Path -PathType Leaf)) { throw "Missing $Path" }
    $actual = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $Expected) { throw "SHA-256 mismatch for $Path" }
}

New-Item -ItemType Directory -Path $experiment -Force | Out-Null
try {
    Assert-Hash $Binary $ExpectedHash
    Assert-Hash (Join-Path $sourceForest 'forest.json') '4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f'
    Assert-Hash (Join-Path $sourceForest 'field-results\generator.json') '23c5f097b18216d35b1c7938008ef51381aea3e05a92d869d524f5d84cc2f56b'
    if (!(Test-Path -LiteralPath $logs -PathType Container)) { throw 'Certified field logs unavailable' }
    foreach ($case in $cases) {
        $beacon = Join-Path $RuntimeRoot "daily\state\jgajek\$($case.date)\beacon.json"
        if (!(Test-Path -LiteralPath $beacon -PathType Leaf)) { throw "Missing $beacon" }
    }
    $dailyStatus = Join-Path $RuntimeRoot 'daily-ss128\state\jgajek\2026-12-21\status.json'
    $daily = Get-Content -Raw -LiteralPath $dailyStatus | ConvertFrom-Json
    $job = @($daily.jobs | Where-Object { $_.curve -eq 'ss-128' })
    if ($job.Count -ne 1 -or $job[0].status -ne 'submitted') {
        throw 'The live SS-128 daily job is not submitted'
    }
    $available = [long][Diagnostics.Process]::GetCurrentProcess().ProcessorAffinity
    if (([long]65535 -band $available) -ne [long]65535) { throw 'P-core affinity mask unavailable' }
    if ($PlanOnly) {
        [pscustomobject]@{ binary = $Binary; output = $experiment; logs = $logs; cases = $cases } |
            ConvertTo-Json -Depth 4
        return
    }
    foreach ($case in $cases) {
        $dir = Join-Path (Join-Path $experiment $case.date) $case.name
        $forest = Join-Path $dir 'forest'
        $results = Join-Path $forest 'field-results'
        $proof = Join-Path $dir 'proof.json'
        $result = Join-Path $dir 'result.json'
        New-Item -ItemType Directory -Path $results -Force | Out-Null
        if (Test-Path -LiteralPath $result -PathType Leaf) {
            if (!(Test-Path -LiteralPath $proof -PathType Leaf)) {
                throw "Result without proof: $dir"
            }
            & $Binary verify $proof | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "Invalid existing case: $dir" }
            continue
        }
        $stdout = Join-Path $dir 'solve.stdout.log'
        $stderr = Join-Path $dir 'solve.stderr.log'
        if (!(Test-Path -LiteralPath $proof -PathType Leaf)) {
            if (Test-Path -LiteralPath (Join-Path $forest 'shift-progress.json')) {
                throw "Unexpected target-specific progress in $forest"
            }
            Copy-Item -LiteralPath (Join-Path $sourceForest 'forest.json') -Destination (Join-Path $forest 'forest.json') -Force
            Copy-Item -LiteralPath (Join-Path $sourceForest 'field-results\generator.json') -Destination (Join-Path $results 'generator.json') -Force
            $beacon = Join-Path $RuntimeRoot "daily\state\jgajek\$($case.date)\beacon.json"
            $arguments = @('solve', '--curve', 'ss-128', '--handle', 'jgajek', '--date', $case.date,
                '--beacon', $beacon, '--field-logs', $logs, '--sieve-descent', $forest,
                '--preload-field-logs', '--preload-seconds', '600', '--beacon-wait-seconds', '60',
                '--threads', '16', '--sieve-trials', '10000000', '--max-seconds', '300', '--out', $proof)
            $env:ECDLP_QUARTIC_SYMMETRIC_GRAM = $case.symmetric
            $env:ECDLP_PROFILE_QUARTIC = '1'
            $gpu = @(Get-CimInstance Win32_Process | Where-Object {
                $_.Name -eq 'ecdlp.exe' -and $_.CommandLine -match 'solve --curve bn-96'
            }).Count -eq 1
            $started = [datetime]::UtcNow.ToString('o')
            $process = Start-Process -FilePath $Binary -ArgumentList $arguments -WindowStyle Hidden `
                -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru
            $process.ProcessorAffinity = [IntPtr]65535
            if (!$process.WaitForExit(300000)) {
                Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
                throw "$($case.name) exceeded the 300-second solve budget"
            }
            if (!(Test-Path -LiteralPath $proof -PathType Leaf)) {
                throw "$($case.name) exited without a proof"
            }
        } else {
            if (!(Test-Path -LiteralPath $stdout -PathType Leaf) -or
                !(Test-Path -LiteralPath $stderr -PathType Leaf)) {
                throw "Existing proof lacks solver logs: $dir"
            }
            $gpu = $null
            $started = (Get-Item -LiteralPath $stderr).CreationTimeUtc.ToString('o')
        }
        & $Binary verify $proof | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "Invalid proof for $($case.name)" }
        $searchLines = @(Get-Content -LiteralPath $stderr | Where-Object { $_.StartsWith('Curve-log search: ') })
        $phaseLines = @(Get-Content -LiteralPath $stderr | Where-Object { $_.StartsWith('Quartic phase profile: ') })
        if ($searchLines.Count -ne 1 -or $phaseLines.Count -ne 1) { throw "Missing telemetry for $dir" }
        $search = $searchLines[0].Substring('Curve-log search: '.Length) | ConvertFrom-Json
        $phase = $phaseLines[0].Substring('Quartic phase profile: '.Length) | ConvertFrom-Json
        $proofData = Get-Content -Raw -LiteralPath $proof | ConvertFrom-Json
        [pscustomobject]@{
            variant = $case.name; date = $case.date; symmetric_gram = $case.symmetric
            binary_sha256 = $ExpectedHash; proof_sha256 = (Get-FileHash -LiteralPath $proof -Algorithm SHA256).Hash.ToLowerInvariant()
            forest_sha256 = (Get-FileHash -LiteralPath (Join-Path $forest 'forest.json') -Algorithm SHA256).Hash.ToLowerInvariant()
            threads = 16; affinity_mask = '0x0000ffff'; bn96_active_at_start = $gpu
            started_utc = $started; completed_utc = [datetime]::UtcNow.ToString('o')
            compute_ms = $proofData.compute_ms; trials = $search.trials
            field_logs_sha256 = $search.field_logs_sha256; phase = $phase
        } | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $result -Encoding UTF8
    }
} catch {
    [IO.File]::WriteAllText((Join-Path $experiment 'task-error.log'), ($_ | Out-String), [Text.UTF8Encoding]::new($false))
    exit 1
} finally {
    Remove-Item Env:ECDLP_QUARTIC_SYMMETRIC_GRAM -ErrorAction SilentlyContinue
    Remove-Item Env:ECDLP_PROFILE_QUARTIC -ErrorAction SilentlyContinue
}
