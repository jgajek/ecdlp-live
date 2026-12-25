param(
    [Parameter(Mandatory = $true)][string]$Baseline,
    [Parameter(Mandatory = $true)][string]$Candidate,
    [Parameter(Mandatory = $true)][string]$OutDir,
    [string]$Date = '2026-12-24',
    [switch]$Reverse
)
$ErrorActionPreference = 'Stop'
$root = 'C:\Users\jgaje\ecdlp-live-runtime'
$config = Get-Content -LiteralPath (Join-Path $root 'daily-ss128\daily-v0.7.37.json') -Raw | ConvertFrom-Json
$template = [string]$config.field_logs.'ss-128'.descent_directory
$logs = [string]$config.field_logs.'ss-128'.logs
$beacon = Join-Path $root "daily\state\jgajek\$Date\beacon.json"
$OutDir = [IO.Path]::GetFullPath($OutDir)
$Baseline = (Resolve-Path -LiteralPath $Baseline).Path
$Candidate = (Resolve-Path -LiteralPath $Candidate).Path
if (Test-Path -LiteralPath $OutDir) {
    if (!(Test-Path -LiteralPath (Join-Path $OutDir 'baseline\proof.json')) -or
        (Test-Path -LiteralPath (Join-Path $OutDir 'candidate'))) {
        throw "Output directory cannot be resumed: $OutDir"
    }
}
if ((Get-FileHash (Join-Path $template 'forest.json') -Algorithm SHA256).Hash -ne
    '4044073861BDADB0CC0E27D68515987592F7C63742F9AB6DB396A4EED6BEB96F') {
    throw 'Generator-only forest differs from archived control'
}
if ((Get-FileHash (Join-Path $template 'field-results\generator.json') -Algorithm SHA256).Hash -ne
    '23C5F097B18216D35B1C7938008EF51381AEA3E05A92D869D524F5D84CC2F56B') {
    throw 'Generator cache differs from archived control'
}
if (!(Test-Path -LiteralPath $logs) -or !(Test-Path -LiteralPath $beacon)) { throw 'Missing signed input' }
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
$previous = [Environment]::GetEnvironmentVariable('ECDLP_QUARTIC_BALANCED_NORM_PRODUCT', 'Process')
try {
    $results = @()
    $arms = @(@{name='baseline';binary=$Baseline;balanced=$false},
        @{name='candidate';binary=$Candidate;balanced=$true})
    if ($Reverse) { [Array]::Reverse($arms) }
    foreach ($arm in $arms) {
        $run = Join-Path $OutDir $arm.name
        $forest = Join-Path $run 'forest'
        $cache = Join-Path $forest 'field-results'
        $proof = Join-Path $run 'proof.json'
        $wall = $null
        if (!(Test-Path -LiteralPath $proof)) {
            if (Test-Path -LiteralPath $run) { throw "Incomplete $($arm.name) output exists" }
            New-Item -ItemType Directory -Path $cache -Force | Out-Null
            Copy-Item -LiteralPath (Join-Path $template 'forest.json') -Destination $forest
            Copy-Item -LiteralPath (Join-Path $template 'field-results\generator.json') -Destination $cache
            if ($arm.balanced) { $env:ECDLP_QUARTIC_BALANCED_NORM_PRODUCT = '1' }
            else { Remove-Item Env:ECDLP_QUARTIC_BALANCED_NORM_PRODUCT -ErrorAction SilentlyContinue }
            $args = @('solve','--curve','ss-128','--handle','jgajek','--date',$Date,
                '--beacon',$beacon,'--backend','auto','--field-logs',$logs,
                '--sieve-descent',$forest,'--preload-field-logs','--preload-seconds','300',
                '--beacon-wait-seconds','60','--threads','16','--max-seconds','1200',
                '--sieve-trials','10000000','--out',$proof)
            $timer = [Diagnostics.Stopwatch]::StartNew()
            $process = Start-Process -FilePath $arm.binary -ArgumentList $args `
                -WorkingDirectory $run -RedirectStandardOutput (Join-Path $run 'stdout.log') `
                -RedirectStandardError (Join-Path $run 'stderr.log') -WindowStyle Hidden -PassThru
            $process.ProcessorAffinity = [IntPtr]65535
            $process.WaitForExit()
            $timer.Stop()
            $wall = $timer.Elapsed.TotalSeconds
            if (($null -ne $process.ExitCode -and $process.ExitCode -ne 0) -or
                !(Test-Path -LiteralPath $proof)) {
                throw "$($arm.name) failed with exit $($process.ExitCode)"
            }
        }
        & $arm.binary verify $proof | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "$($arm.name) proof failed native verification" }
        $data = Get-Content -LiteralPath $proof -Raw | ConvertFrom-Json
        $line = Get-Content -LiteralPath (Join-Path $run 'stderr.log') |
            Where-Object { $_.StartsWith('Curve-log search: ') } | Select-Object -Last 1
        if (!$line) { throw "Missing $($arm.name) search telemetry" }
        $telemetry = $line.Substring('Curve-log search: '.Length) | ConvertFrom-Json
        $results += [pscustomobject]@{
            name = $arm.name
            binary_sha256 = (Get-FileHash -LiteralPath $arm.binary -Algorithm SHA256).Hash
            proof_sha256 = (Get-FileHash -LiteralPath $proof -Algorithm SHA256).Hash
            signature_hex = $data.signature_hex
            compute_ms = $data.compute_ms
            trials = $telemetry.trials[1]
            trials_per_second = [double]$telemetry.trials[1] / ($data.compute_ms / 1000.0)
            process_wall_seconds = $wall
        }
        $results[-1] | ConvertTo-Json -Compress
    }
    if ($results[0].signature_hex -ne $results[1].signature_hex) {
        throw 'Matched signed target yielded different signatures'
    }
    $json = [pscustomobject]@{date=$Date;results=$results;submitted=$false} | ConvertTo-Json -Depth 5
    [IO.File]::WriteAllText((Join-Path $OutDir 'summary.json'),
        $json + [Environment]::NewLine, (New-Object Text.UTF8Encoding($false)))
    $json
} finally {
    [Environment]::SetEnvironmentVariable('ECDLP_QUARTIC_BALANCED_NORM_PRODUCT', $previous, 'Process')
}
