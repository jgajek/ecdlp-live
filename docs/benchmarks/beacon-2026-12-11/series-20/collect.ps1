$ErrorActionPreference = 'Stop'
$Root = 'C:\Users\jgaje\ecdlp-live-runtime\joint-beacon'
$Collector = Join-Path $Root 'benchmark-workstation-cpu.ps1'
$Output = Join-Path $Root 'comparison-20'
if (Test-Path -LiteralPath $Output) { throw 'Comparison directory already exists' }
$null = New-Item -ItemType Directory -Path $Output
$Report = [ordered]@{
    schema = 'ecdlp-participant/beacon-solve-comparison/v1'
    machine = 'Windows 11 x64, i9-14900K, RTX 4090'
    conditions = 'Alternating baseline/candidate order; fresh CPU process and directory per solve; 4 CPU workers; signed original daily targets; full launch-through-proof wall time. The pre-existing long ECDLP-96 CUDA job remains active on the GPU throughout, so this is a paired development comparison under that concurrent load. No submissions.'
    binaries = [ordered]@{}
    runs = @()
    complete = $false
}
foreach ($Label in @('baseline','candidate')) {
    $Exe = Join-Path $Root "$Label.exe"
    $Report.binaries[$Label] = [ordered]@{
        sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $Exe).Hash.ToLowerInvariant()
        version = [string](& $Exe --version)
    }
    if ($LASTEXITCODE -ne 0) { throw "Cannot read $Label version" }
}
function Save-Report {
    $Report | ConvertTo-Json -Depth 12 | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $Output 'results.pending.json')
    Move-Item -LiteralPath (Join-Path $Output 'results.pending.json') -Destination (Join-Path $Output 'results.json') -Force
}
Save-Report
for ($Repetition=0; $Repetition -lt 20; $Repetition++) {
    foreach ($Date in @('2026-12-09','2026-12-10','2026-12-11')) {
        foreach ($Curve in @('ecdlp-36','ss-36')) {
            $Labels = if ($Repetition % 2 -eq 0) { @('baseline','candidate') } else { @('candidate','baseline') }
            foreach ($Label in $Labels) {
                $Name = "$Label-$Date-$Curve-r$Repetition"
                $Case = Join-Path $Output $Name
                $null = & $Collector -Binary (Join-Path $Root "$Label.exe") -Beacon (Join-Path $Root "beacon-$Date.json") -Date $Date -Curve $Curve -OutputDirectory $Case -Threads 4 -Seconds 30 -Handle VERIFY_BENCH
                $Entry = Get-Content -Raw -LiteralPath (Join-Path $Case 'results.json') | ConvertFrom-Json
                if ($Entry.status -cne 'verified-native') { throw "Solve incomplete: $Name" }
                $Report.runs += [ordered]@{
                    label=$Label; date=$Date; curve=$Curve; repetition=$Repetition
                    wall_seconds=$Entry.solve_wall_seconds
                    compute_ms=$Entry.reported_compute_ms
                    proof="$Name/proof.json"; proof_sha256=$Entry.proof_sha256
                }
                Save-Report
            }
        }
    }
}
$Report.complete=$true
Save-Report
Write-Output '240 complete original signed CPU solves verified natively; independent audit pending.'
