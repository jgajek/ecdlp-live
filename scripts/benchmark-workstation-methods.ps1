# Complete, original signed daily-target solves only. This script never submits.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Binary,
    [Parameter(Mandatory)][string]$FixtureDirectory,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [int]$Seconds = 180
)
$ErrorActionPreference = 'Stop'
if ($Seconds -lt 1 -or $Seconds -gt 86400) { throw 'Seconds must be 1-86400' }
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$FixtureDirectory = (Resolve-Path -LiteralPath $FixtureDirectory).Path
if (Test-Path -LiteralPath $OutputDirectory) { throw 'OutputDirectory must be new' }
$null = New-Item -ItemType Directory -Path $OutputDirectory
$OutputDirectory = (Resolve-Path -LiteralPath $OutputDirectory).Path
$Hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $Binary).Hash.ToLowerInvariant()
if ($Hash -ne 'fb5ecf4495ea6f6812cad0be8aa98e488ad49dc73160337bdab1965ca2718477') { throw 'Expected the published v0.7.9 CUDA executable' }
$Plan = @(
    @{curve='ecdlp-36'; backend='native'; threads=4}, @{curve='ecdlp-36'; backend='crandall'; threads=4},
    @{curve='ecdlp-52'; backend='native'; threads=16}, @{curve='ecdlp-52'; backend='crandall'; threads=16},
    @{curve='ecdlp-64'; backend='native'; threads=12}, @{curve='ecdlp-64'; backend='crandall'; threads=12},
    @{curve='ss-36'; backend='native'; threads=4}, @{curve='ss-36'; backend='crandall'; threads=4}, @{curve='ss-36'; backend='mov'; threads=4},
    @{curve='ss-52'; backend='native'; threads=12}, @{curve='ss-52'; backend='crandall'; threads=12}, @{curve='ss-52'; backend='mov'; threads=12}
)
$Report = [ordered]@{schema='ecdlp-participant/workstation-method-solves/v1'; binary_sha256=$Hash; conditions='Fresh process and directory per original signed daily target; serial runs; wall time from launch to proof output; no submissions'; seconds_per_case=$Seconds; runs=@(); complete=$false}
function Save-Report {
    $Report | ConvertTo-Json -Depth 10 | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $OutputDirectory 'results.pending.json')
    Move-Item -Force -LiteralPath (Join-Path $OutputDirectory 'results.pending.json') -Destination (Join-Path $OutputDirectory 'results.json')
}
Save-Report
foreach ($Date in @('2026-12-09','2026-12-10','2026-12-11')) {
    $Beacon = Join-Path $FixtureDirectory "beacon-$Date.json"
    $BeaconData = Get-Content -Raw -LiteralPath $Beacon | ConvertFrom-Json
    foreach ($Spec in $Plan) {
        $Curve = $Spec.curve; $Backend = $Spec.backend; $Threads = $Spec.threads
        $Name = "$Date-$Curve-$Backend-t$Threads"
        $Case = Join-Path $OutputDirectory "cases/$Name"
        $null = New-Item -ItemType Directory -Path $Case -Force
        $Entry = [ordered]@{date=$Date; round=$BeaconData.round; curve=$Curve; backend=$Backend; threads=$Threads; status='incomplete'}
        Push-Location -LiteralPath $Case
        $Timer = [Diagnostics.Stopwatch]::StartNew()
        try {
            $OldPreference = $ErrorActionPreference; $ErrorActionPreference = 'Continue'; $global:LASTEXITCODE = -1
            try { & $Binary solve --curve $Curve --backend $Backend --threads $Threads --handle METHOD_BENCH --date $Date --beacon $Beacon --max-seconds $Seconds --out proof.json 1> solve.stdout.log 2> solve.stderr.log; $Exit = $LASTEXITCODE }
            finally { $ErrorActionPreference = $OldPreference }
        } finally { $Timer.Stop(); Pop-Location }
        if ($Exit -eq 0 -and (Test-Path -LiteralPath (Join-Path $Case 'proof.json'))) {
            $Proof = Get-Content -Raw -LiteralPath (Join-Path $Case 'proof.json') | ConvertFrom-Json
            if ($Proof.curve_id -cne $Curve -or $Proof.handle -cne 'METHOD_BENCH' -or $Proof.beacon.round -ne $BeaconData.round) { throw "Proof identity mismatch: $Name" }
            $OldPreference = $ErrorActionPreference; $ErrorActionPreference = 'Continue'; $global:LASTEXITCODE = -1
            try { & $Binary verify (Join-Path $Case 'proof.json') 1> (Join-Path $Case 'verify.stdout.log') 2> (Join-Path $Case 'verify.stderr.log'); $VerifyExit = $LASTEXITCODE }
            finally { $ErrorActionPreference = $OldPreference }
            if ($VerifyExit -ne 0) { throw "Native proof verification failed: $Name" }
            $Entry.status = 'verified-native'; $Entry.solve_wall_seconds = $Timer.Elapsed.TotalSeconds
            $Entry.proof = "cases/$Name/proof.json"
            $Entry.proof_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $Case 'proof.json')).Hash.ToLowerInvariant()
        } elseif ($Exit -ne 0) {
            if (Test-Path -LiteralPath (Join-Path $Case 'proof.json')) { throw "Failed run left a proof: $Name" }
            $Entry.reason = ((Get-Content -Raw -LiteralPath (Join-Path $Case 'solve.stderr.log')) -replace '\s+', ' ').Trim()
        } else { throw "No proof from successful run: $Name" }
        $Report.runs += $Entry; Save-Report
        Write-Output "$Name $($Entry.status) $($Entry.solve_wall_seconds)"
    }
}
$Report.complete = $true; Save-Report
