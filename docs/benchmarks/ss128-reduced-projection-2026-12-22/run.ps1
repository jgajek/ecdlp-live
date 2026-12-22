[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Baseline,
    [Parameter(Mandatory)][string]$Candidate,
    [Parameter(Mandatory)][string]$BaselineHash,
    [Parameter(Mandatory)][string]$CandidateHash,
    [string]$RuntimeRoot = 'C:\Users\jgaje\ecdlp-live-runtime'
)
$ErrorActionPreference = 'Stop'
$experiment = Join-Path $RuntimeRoot 'experiments\ss128-reduced-projection-2026-12-22'
$sourceForest = Join-Path $RuntimeRoot 'benchmarks\ss128-p16-2026-12-19\forest'
$config = Join-Path $RuntimeRoot 'daily-ss128\daily-v0.7.37.json'
$logs = [string](Get-Content -Raw -LiteralPath $config | ConvertFrom-Json).field_logs.'ss-128'.logs
$cases = @(
    [pscustomobject]@{ date='2026-12-20'; name='baseline'; binary=$Baseline; hash=$BaselineHash },
    [pscustomobject]@{ date='2026-12-20'; name='candidate'; binary=$Candidate; hash=$CandidateHash },
    [pscustomobject]@{ date='2026-12-21'; name='candidate'; binary=$Candidate; hash=$CandidateHash },
    [pscustomobject]@{ date='2026-12-21'; name='baseline'; binary=$Baseline; hash=$BaselineHash },
    [pscustomobject]@{ date='2026-12-22'; name='baseline'; binary=$Baseline; hash=$BaselineHash },
    [pscustomobject]@{ date='2026-12-22'; name='candidate'; binary=$Candidate; hash=$CandidateHash }
)
function Assert-Hash([string]$Path, [string]$Expected) {
    if (!(Test-Path -LiteralPath $Path -PathType Leaf)) { throw "Missing $Path" }
    $actual = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $Expected.ToLowerInvariant()) { throw "SHA-256 mismatch for $Path" }
}
New-Item -ItemType Directory -Path $experiment -Force | Out-Null
try {
    Assert-Hash $Baseline $BaselineHash
    Assert-Hash $Candidate $CandidateHash
    Assert-Hash (Join-Path $sourceForest 'forest.json') '4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f'
    Assert-Hash (Join-Path $sourceForest 'field-results\generator.json') '23c5f097b18216d35b1c7938008ef51381aea3e05a92d869d524f5d84cc2f56b'
    if (!(Test-Path -LiteralPath $logs -PathType Container)) { throw 'Certified logs unavailable' }
    $daily = Get-Content -Raw -LiteralPath (Join-Path $RuntimeRoot 'daily-ss128\state\jgajek\2026-12-22\status.json') | ConvertFrom-Json
    $job = @($daily.jobs | Where-Object { $_.curve -eq 'ss-128' })
    if ($job.Count -ne 1 -or $job[0].status -ne 'submitted') { throw 'Live SS-128 job is not submitted' }
    if (([long]65535 -band [long][Diagnostics.Process]::GetCurrentProcess().ProcessorAffinity) -ne [long]65535) {
        throw 'P-core affinity unavailable'
    }
    foreach ($case in $cases) {
        $dir = Join-Path (Join-Path $experiment $case.date) $case.name
        $forest = Join-Path $dir 'forest'
        $results = Join-Path $forest 'field-results'
        $proof = Join-Path $dir 'proof.json'
        $result = Join-Path $dir 'result.json'
        New-Item -ItemType Directory -Path $results -Force | Out-Null
        if (Test-Path -LiteralPath $result -PathType Leaf) {
            Assert-Hash $proof ((Get-Content -Raw -LiteralPath $result | ConvertFrom-Json).proof_sha256)
            & $case.binary verify $proof | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "Invalid completed case $dir" }
            continue
        }
        $beacon = Join-Path $RuntimeRoot "daily\state\jgajek\$($case.date)\beacon.json"
        if (!(Test-Path -LiteralPath $beacon -PathType Leaf)) { throw "Missing $beacon" }
        if (Test-Path -LiteralPath $proof -PathType Leaf) { throw "Unrecorded proof $dir" }
        if (Test-Path -LiteralPath (Join-Path $forest 'shift-progress.json')) { throw "Unexpected progress $dir" }
        Copy-Item -LiteralPath (Join-Path $sourceForest 'forest.json') -Destination (Join-Path $forest 'forest.json') -Force
        Copy-Item -LiteralPath (Join-Path $sourceForest 'field-results\generator.json') -Destination (Join-Path $results 'generator.json') -Force
        $args = @('solve','--curve','ss-128','--handle','jgajek','--date',$case.date,
            '--beacon',$beacon,'--field-logs',$logs,'--sieve-descent',$forest,
            '--preload-field-logs','--preload-seconds','600','--beacon-wait-seconds','60',
            '--threads','16','--sieve-trials','10000000','--max-seconds','300','--out',$proof)
        $env:ECDLP_PROFILE_QUARTIC = '1'
        $gpu = @(Get-CimInstance Win32_Process | Where-Object {
            $_.Name -eq 'ecdlp.exe' -and $_.CommandLine -match 'solve --curve ecdlp-96'
        }).Count -eq 1
        $bn96 = @(Get-CimInstance Win32_Process | Where-Object {
            $_.Name -eq 'ecdlp.exe' -and $_.CommandLine -match 'solve --curve bn-96'
        }).Count -eq 1
        $started = [datetime]::UtcNow.ToString('o')
        $stdout = Join-Path $dir 'solve.stdout.log'
        $stderr = Join-Path $dir 'solve.stderr.log'
        $process = Start-Process -FilePath $case.binary -ArgumentList $args -WindowStyle Hidden `
            -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru
        $process.ProcessorAffinity = [IntPtr]65535
        if (!$process.WaitForExit(300000)) {
            Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
            throw "Timed out $dir"
        }
        if (!(Test-Path -LiteralPath $proof -PathType Leaf)) { throw "No proof $dir" }
        & $case.binary verify $proof | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "Invalid proof $dir" }
        $search = @(Get-Content -LiteralPath $stderr | Where-Object { $_.StartsWith('Curve-log search: ') })
        $phase = @(Get-Content -LiteralPath $stderr | Where-Object { $_.StartsWith('Quartic phase profile: ') })
        if ($search.Count -ne 1 -or $phase.Count -ne 1) { throw "Missing telemetry $dir" }
        $searchData = $search[0].Substring('Curve-log search: '.Length) | ConvertFrom-Json
        $phaseData = $phase[0].Substring('Quartic phase profile: '.Length) | ConvertFrom-Json
        $proofData = Get-Content -Raw -LiteralPath $proof | ConvertFrom-Json
        [pscustomobject]@{
            date=$case.date; variant=$case.name; binary_sha256=$case.hash.ToLowerInvariant()
            proof_sha256=(Get-FileHash -LiteralPath $proof -Algorithm SHA256).Hash.ToLowerInvariant()
            forest_sha256=(Get-FileHash -LiteralPath (Join-Path $forest 'forest.json') -Algorithm SHA256).Hash.ToLowerInvariant()
            started_utc=$started; completed_utc=[datetime]::UtcNow.ToString('o')
            threads=16; affinity_mask='0x0000ffff'; ecdlp96_active_at_start=$gpu
            bn96_active_at_start=$bn96
            compute_ms=$proofData.compute_ms
            trials=$searchData.trials; field_logs_sha256=$searchData.field_logs_sha256
            phase=$phaseData
        } | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $result -Encoding UTF8
        [Console]::WriteLine("STATUS completed $($case.date) $($case.name) trials=$($searchData.trials) compute_ms=$($proofData.compute_ms)")
    }
} catch {
    [IO.File]::WriteAllText((Join-Path $experiment 'task-error.log'), ($_ | Out-String), [Text.UTF8Encoding]::new($false))
    exit 1
} finally {
    Remove-Item Env:ECDLP_PROFILE_QUARTIC -ErrorAction SilentlyContinue
}
