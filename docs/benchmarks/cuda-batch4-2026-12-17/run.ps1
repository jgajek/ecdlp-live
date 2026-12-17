param([switch]$PreflightOnly)
$ErrorActionPreference = 'Stop'

$Root = 'C:\Users\jgaje\ecdlp-live-runtime'
$Directory = Join-Path $Root 'experiments\cuda-batch4-2026-12-16'
$Candidate = Join-Path $Directory 'candidate.exe'
$Baseline = Join-Path $Root 'v0.7.45-staged\cuda\ecdlp-participant-v0.7.45-x86_64-pc-windows-msvc-cuda\ecdlp.exe'
$Nvrtc = Join-Path $Root 'nvrtc-12.9.86\nvidia\cuda_nvrtc\bin'
$Output = Join-Path $Directory 'signed-comparison'
$Log = Join-Path $Directory 'signed-comparison.log'
$Results = Join-Path $Output 'results.jsonl'
$Deadline = ([datetimeoffset]'2026-12-17T07:10:00Z').UtcDateTime

function Write-Log([string]$Message) {
    Add-Content -LiteralPath $Log -Value "$([datetime]::UtcNow.ToString('o')) $Message"
}
function Check-Hash([string]$Path, [string]$Expected) {
    if (-not (Test-Path -LiteralPath $Path)) { throw "Missing input: $Path" }
    $Actual = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($Actual -ne $Expected) { throw "SHA-256 mismatch: $Path" }
}
function Start-LoggedProcess([string]$File, [string[]]$Arguments,
        [string]$Stdout, [string]$Stderr) {
    # Windows PowerShell 5.1 can return a null ExitCode from Start-Process
    # when its -RedirectStandard* options are used. Let cmd.exe own the file
    # redirection, so its observable exit code is the solver's exit code.
    if (@($File, $Stdout, $Stderr) | Where-Object { $_ -match '["&|<>^%]' }) {
        throw 'Unsafe character in process or log path'
    }
    if ($Arguments | Where-Object { $_ -match '[\s"&|<>^%]' }) {
        throw 'Unsafe character in process argument'
    }
    $Line = '"' + $File + '" ' + ($Arguments -join ' ') +
        ' 1>"' + $Stdout + '" 2>"' + $Stderr + '"'
    return Start-Process -FilePath $env:ComSpec `
        -ArgumentList ('/d /s /c "' + $Line + '"') -WindowStyle Hidden -PassThru
}
function Stop-ProcessTree([int]$ProcessId) {
    & (Join-Path $env:WINDIR 'System32\taskkill.exe') /T /F /PID $ProcessId *> $null
}

Check-Hash $Candidate '840da5e35b8c0c6c8aec48707581da2f5c48d27795c21c7a0543636af144ab48'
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
if ($Now -lt ([datetimeoffset]'2026-12-17T06:30:00Z').UtcDateTime -or
    $Now -gt ([datetimeoffset]'2026-12-17T06:45:00Z').UtcDateTime) {
    throw 'Signed comparison outside guarded post-SS-128 window'
}
foreach ($TaskName in 'ecdlp-live-ss128-image-pair-2026-12-17',
        'ecdlp-live-ss128-gram-incremental-pair-2026-12-17') {
    if ((Get-ScheduledTask -TaskName $TaskName -ErrorAction Stop).State -eq 'Running') {
        Write-Log "Deferred: $TaskName is still running"
        return
    }
}
$OtherWork = @(Get-CimInstance Win32_Process -Filter "Name = 'ecdlp.exe'" |
    Where-Object { $_.CommandLine -notmatch '\bdaily\s+run\b' -and
        $_.CommandLine -notmatch 'solve --curve bn-96' })
$OtherCandidate = @(Get-CimInstance Win32_Process |
    Where-Object { $_.Name -in @('candidate.exe','candidate32.exe','candidate4.exe') })
if ($OtherWork.Count -ne 0 -or $OtherCandidate.Count -ne 0) {
    Write-Log 'Deferred: another solver child remains active'
    return
}
$env:PATH = "$Nvrtc;$env:PATH"
$CheckOut = Join-Path $Directory 'cuda-check.stdout.log'
$CheckErr = Join-Path $Directory 'cuda-check.stderr.log'
$Check = Start-LoggedProcess $Candidate @('cuda-check', '--device', '0') $CheckOut $CheckErr
if (-not $Check.WaitForExit(300000)) {
    Stop-ProcessTree $Check.Id
    throw 'Four-walk candidate cuda-check exceeded 300 seconds'
}
$Check.Refresh()
if ($Check.ExitCode -ne 0) { throw "Four-walk candidate cuda-check failed: $($Check.ExitCode)" }
Write-Log 'PASS cuda-check'
New-Item -ItemType Directory -Path $Output -Force | Out-Null
if (Test-Path -LiteralPath $Results) {
    throw 'Comparison results already exist; refusing duplicate run'
}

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
        Write-Log 'Stopped before next case: guarded benchmark deadline'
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
    $BN = @(Get-CimInstance Win32_Process -Filter "Name = 'ecdlp.exe'" |
        Where-Object { $_.CommandLine -match 'solve --curve bn-96' })
    $BNPid = if ($BN.Count -eq 1) { $BN[0].ProcessId } else { 0 }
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
        verified=$Verified;proof=$Proof;stderr=$Stderr;background_bn_pid=$BNPid
    }
    Add-Content -LiteralPath $Results -Value ($Entry | ConvertTo-Json -Compress)
    $Completed++
    Write-Log "Finished $Name elapsed_s=$Elapsed exit=$Exit verified=$Verified"
    if (-not $Verified) { $Failures++ }
}
Write-Log "Comparison complete; completed=$Completed/$($Cases.Count) failures=$Failures"
if ($Completed -ne $Cases.Count) { throw 'Comparison stopped before all signed-solve cases completed' }
if ($Failures) { throw "$Failures signed-solve cases failed" }
foreach ($Date in '2026-12-14','2026-12-15') {
    foreach ($Curve in 'ecdlp-64','ss-68') {
        $Prefix = "$Date-$Curve"
        $A = Get-Content -Raw -LiteralPath (Join-Path $Output "$Prefix-baseline.proof.json") | ConvertFrom-Json
        $B = Get-Content -Raw -LiteralPath (Join-Path $Output "$Prefix-candidate.proof.json") | ConvertFrom-Json
        if ($A.curve_id -ne $Curve -or $B.curve_id -ne $Curve -or
            $A.handle -ne 'jgajek' -or $B.handle -ne 'jgajek' -or
            $A.beacon.round -ne $B.beacon.round -or
            $A.public_key_compressed -ne $B.public_key_compressed -or
            $A.message -ne $B.message -or
            $A.signature_hex -ne $B.signature_hex) {
            throw "Signed target or deterministic proof differs within $Prefix pair"
        }
    }
}
Write-Log 'PASS every baseline/candidate pair has the same signed target and deterministic signature'
