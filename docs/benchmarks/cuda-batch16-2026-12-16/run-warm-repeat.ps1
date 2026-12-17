param([switch]$PreflightOnly)
$ErrorActionPreference = 'Stop'

$Root = 'C:\Users\jgaje\ecdlp-live-runtime'
$Launcher = Join-Path $Root 'experiments\workstation-logged-process.ps1'
if ((Get-FileHash -LiteralPath $Launcher -Algorithm SHA256).Hash.ToLowerInvariant() -ne
    'd084513ab231d118023545364731bc5fe53300113f8b2ebf3b164706118cad9a') {
    throw 'Workstation process launcher SHA-256 mismatch'
}
. $Launcher
$Directory = Join-Path $Root 'experiments\cuda-batch16-2026-12-16'
$Candidate = Join-Path $Directory 'candidate.exe'
$Baseline = Join-Path $Root 'v0.7.45-staged\cuda\ecdlp-participant-v0.7.45-x86_64-pc-windows-msvc-cuda\ecdlp.exe'
$Nvrtc = Join-Path $Root 'nvrtc-12.9.86\nvidia\cuda_nvrtc\bin'
$HardwareLog = Join-Path $Directory 'hardware-check.log'
$Output = Join-Path $Directory 'signed-comparison-rep2'
$Log = Join-Path $Directory 'signed-comparison-rep2.log'
$Results = Join-Path $Output 'results.jsonl'
$Deadline = ([datetimeoffset]'2026-12-16T23:45:00Z').UtcDateTime

function Write-Log([string]$Message) {
    Add-Content -LiteralPath $Log -Value "$([datetime]::UtcNow.ToString('o')) $Message"
}
function Check-Hash([string]$Path, [string]$Expected) {
    if (-not (Test-Path -LiteralPath $Path)) { throw "Missing input: $Path" }
    $Actual = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($Actual -ne $Expected) { throw "SHA-256 mismatch: $Path" }
}

Check-Hash $Candidate '3f491dca4923072f610b13d77ae0a1b3e381739be6beee3b2aeac63b487b1a28'
Check-Hash $Baseline '7d3c7ba9ce63e2f9fbcec314d76e54cf2f7e77319532da4bdbd8b10feb94f7fc'
if (-not (Test-Path -LiteralPath $Nvrtc)) { throw 'NVRTC directory missing' }
if ((& $Candidate --version) -ne 'ecdlp 0.7.45' -or
    (& $Baseline --version) -ne 'ecdlp 0.7.45') { throw 'Executable version mismatch' }
foreach ($Date in '2026-12-14','2026-12-15') {
    $Beacon = Join-Path $Root ("daily\state\jgajek\$Date\beacon.json")
    if (-not (Test-Path -LiteralPath $Beacon)) { throw "Missing signed beacon: $Beacon" }
}
if ($PreflightOnly) { Write-Output 'PREFLIGHT=pass'; return }

$Now = [datetime]::UtcNow
if ($Now -lt ([datetimeoffset]'2026-12-16T23:34:00Z').UtcDateTime -or
    $Now -gt ([datetimeoffset]'2026-12-16T23:40:00Z').UtcDateTime) {
    throw 'Signed comparison outside guarded post-BN window'
}
$Hardware = if (Test-Path -LiteralPath $HardwareLog) {
    @(Get-Content -LiteralPath $HardwareLog | Where-Object { $_ -match ' PASS cuda-check ' })
} else { @() }
if ($Hardware.Count -ne 1) {
    Write-Log 'Deferred: candidate CUDA hardware check has not passed'
    return
}
$Pair = Get-ScheduledTask -TaskName 'ecdlp-live-ss128-gram-pair-2026-12-16' -ErrorAction Stop
$W32 = Get-ScheduledTask -TaskName 'ecdlp-live-cuda-batch32-check-2026-12-16' -ErrorAction Stop
if ($Pair.State -eq 'Running' -or $W32.State -eq 'Running') {
    Write-Log 'Deferred: SS-128 comparison or batch-32 hardware check is still running'
    return
}
$OtherWork = @(Get-CimInstance Win32_Process -Filter "Name = 'ecdlp.exe'" |
    Where-Object { $_.CommandLine -notmatch '\bdaily\s+run\b' })
$OtherCandidate = @(Get-CimInstance Win32_Process -Filter "Name = 'candidate32.exe'")
if ($OtherWork.Count -ne 0 -or $OtherCandidate.Count -ne 0) {
    Write-Log 'Deferred: another solver child remains active'
    return
}
New-Item -ItemType Directory -Path $Output -Force | Out-Null
if (Test-Path -LiteralPath $Results) {
    throw 'Comparison results already exist; refusing duplicate run'
}
$env:PATH = "$Nvrtc;$env:PATH"

$Cases = @(
    @{ Date='2026-12-14'; Curve='ecdlp-64'; Variant='baseline' },
    @{ Date='2026-12-14'; Curve='ecdlp-64'; Variant='candidate' },
    @{ Date='2026-12-15'; Curve='ecdlp-64'; Variant='candidate' },
    @{ Date='2026-12-15'; Curve='ecdlp-64'; Variant='baseline' },
    @{ Date='2026-12-14'; Curve='ss-68'; Variant='candidate' },
    @{ Date='2026-12-14'; Curve='ss-68'; Variant='baseline' },
    @{ Date='2026-12-15'; Curve='ss-68'; Variant='baseline' },
    @{ Date='2026-12-15'; Curve='ss-68'; Variant='candidate' }
)
Write-Log 'Starting paired original-signed solve comparison'
$Failures = 0
$Completed = 0
foreach ($Case in $Cases) {
    if ([datetime]::UtcNow -ge $Deadline.AddSeconds(-90)) {
        Write-Log 'Stopped before next case: cutoff protects release cutover'
        break
    }
    $Name = "$($Case.Date)-$($Case.Curve)-$($Case.Variant)"
    $Binary = if ($Case.Variant -eq 'candidate') { $Candidate } else { $Baseline }
    $Beacon = Join-Path $Root ("daily\state\jgajek\$($Case.Date)\beacon.json")
    $Proof = Join-Path $Output "$Name.proof.json"
    $Checkpoint = Join-Path $Output "$Name.checkpoint.json"
    $Stdout = Join-Path $Output "$Name.stdout.log"
    $Stderr = Join-Path $Output "$Name.stderr.log"
    if (Test-Path -LiteralPath $Proof) { throw "Proof already exists: $Proof" }
    $Arguments = @(
        'solve','--curve',$Case.Curve,'--handle','jgajek',
        '--date',$Case.Date,'--beacon',$Beacon,'--backend','cuda',
        '--gpu-kernel','l2','--device','0','--gpu-threads','131072',
        '--dp-bits','19','--max-seconds','60','--max-points','1000000',
        '--checkpoint',$Checkpoint,'--out',$Proof
    )
    $Started = [datetime]::UtcNow
    Write-Log "Starting $Name"
    $Process = Start-LoggedProcess $Binary $Arguments $Stdout $Stderr
    $Limit = [math]::Min(85000,[math]::Max(1000,[int](($Deadline - [datetime]::UtcNow).TotalMilliseconds - 5000)))
    $TimedOut = -not $Process.WaitForExit($Limit)
    if ($TimedOut) {
        Stop-ProcessTree $Process.Id
        $Process.WaitForExit(5000) | Out-Null
        $Exit = -1
    } else {
        $Process.Refresh()
        $Exit = $Process.ExitCode
    }
    $Elapsed = ([datetime]::UtcNow - $Started).TotalSeconds
    $Verified = $false
    if (-not $TimedOut -and $Exit -eq 0 -and (Test-Path -LiteralPath $Proof)) {
        & $Baseline verify $Proof *> (Join-Path $Output "$Name.baseline-verify.log")
        $BaselineOK = $LASTEXITCODE -eq 0
        & $Candidate verify $Proof *> (Join-Path $Output "$Name.candidate-verify.log")
        $Verified = $BaselineOK -and $LASTEXITCODE -eq 0
    }
    $Entry = [ordered]@{
        date=$Case.Date;curve=$Case.Curve;variant=$Case.Variant
        wall_seconds=$Elapsed;exit_code=$Exit;timed_out=$TimedOut
        verified=$Verified;proof=$Proof;stderr=$Stderr
    }
    Add-Content -LiteralPath $Results -Value ($Entry | ConvertTo-Json -Compress)
    $Completed++
    Write-Log "Finished $Name elapsed_s=$Elapsed exit=$Exit verified=$Verified"
    if (-not $Verified) { $Failures++ }
}
Write-Log "Comparison complete; completed=$Completed/$($Cases.Count) failures=$Failures"
if ($Completed -ne $Cases.Count) { throw 'Comparison stopped before all signed-solve cases completed' }
if ($Failures) { throw "$Failures signed-solve cases failed" }
