$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Root = 'C:\Users\jgaje\ecdlp-live-runtime'
$Directory = Join-Path $Root 'experiments\cuda-warp-2026-12-17'
$Candidate = Join-Path $Directory 'candidate.exe'
$Baseline = Join-Path $Directory 'baseline.exe'
$Output = Join-Path $Directory 'signed-comparison'
$Results = Join-Path $Output 'results.jsonl'
$Log = Join-Path $Directory 'signed-comparison.log'
$Deadline = ([datetimeoffset]'2026-12-17T07:30:00Z').UtcDateTime

function Write-Log([string]$Message) {
    Add-Content -LiteralPath $Log -Value "$([datetime]::UtcNow.ToString('o')) $Message"
}
function Check-Hash([string]$Path, [string]$Expected) {
    if (-not (Test-Path -LiteralPath $Path)) { throw "Missing binary: $Path" }
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() -ne $Expected) {
        throw "Binary hash mismatch: $Path"
    }
}
function Start-LoggedProcess([string]$File, [string[]]$Arguments,
        [string]$Stdout, [string]$Stderr) {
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

Check-Hash $Candidate '3812a6168b15f781ccf5a1368ece0f0e90919460a39aecdb54bd6796a6b8d315'
Check-Hash $Baseline 'c9b0ca85ef40e4612483bdba3a9e7b153d0cba6a328104f4f1635f375d3e4373'
if ((& $Candidate --version) -ne 'ecdlp 0.7.13' -or
    (& $Baseline --version) -ne 'ecdlp 0.7.13') { throw 'Executable version mismatch' }
if (Test-Path -LiteralPath $Results) { throw 'Results already exist; refusing a duplicate run' }
if ([datetime]::UtcNow -gt $Deadline.AddMinutes(-5)) { throw 'No guarded time remains' }
$Other = @(Get-CimInstance Win32_Process | Where-Object {
    $_.Name -in @('candidate.exe','baseline.exe') -or
    ($_.Name -eq 'ecdlp.exe' -and $_.CommandLine -notmatch '\bdaily\s+run\b' -and
        $_.CommandLine -notmatch 'solve --curve bn-96')
})
if ($Other.Count) { throw 'Another solver child is active' }
$env:PATH = (Join-Path $Root 'nvrtc-12.9.86\nvidia\cuda_nvrtc\bin') + ';' + $env:PATH
New-Item -ItemType Directory -Path $Output -Force | Out-Null
$Cases = @(
    @{ Date='2026-12-14'; Variant='baseline' },
    @{ Date='2026-12-14'; Variant='candidate' },
    @{ Date='2026-12-15'; Variant='candidate' },
    @{ Date='2026-12-15'; Variant='baseline' }
)
Write-Log 'Starting paired original-signed warp comparison'
foreach ($Case in $Cases) {
    if ([datetime]::UtcNow -ge $Deadline.AddSeconds(-90)) { throw 'Comparison deadline reached' }
    $Name = "$($Case.Date)-ecdlp-64-$($Case.Variant)"
    $Binary = if ($Case.Variant -eq 'candidate') { $Candidate } else { $Baseline }
    $Beacon = Join-Path $Root ("daily\state\jgajek\$($Case.Date)\beacon.json")
    $Proof = Join-Path $Output "$Name.proof.json"
    $Checkpoint = Join-Path $Output "$Name.checkpoint.json"
    $Stdout = Join-Path $Output "$Name.stdout.log"
    $Stderr = Join-Path $Output "$Name.stderr.log"
    if (-not (Test-Path -LiteralPath $Beacon) -or (Test-Path -LiteralPath $Proof)) {
        throw "Missing beacon or existing proof for $Name"
    }
    $Arguments = @('solve','--curve','ecdlp-64','--handle','jgajek',
        '--date',$Case.Date,'--beacon',$Beacon,'--backend','cuda',
        '--device','0','--gpu-threads','131072','--dp-bits','19',
        '--max-seconds','60','--max-points','1000000',
        '--checkpoint',$Checkpoint,'--out',$Proof)
    $BN = @(Get-CimInstance Win32_Process -Filter "Name = 'ecdlp.exe'" |
        Where-Object { $_.CommandLine -match 'solve --curve bn-96' })
    $BNPid = if ($BN.Count -eq 1) { $BN[0].ProcessId } else { 0 }
    $Started = [datetime]::UtcNow
    Write-Log "Starting $Name"
    $Process = Start-LoggedProcess $Binary $Arguments $Stdout $Stderr
    $TimedOut = -not $Process.WaitForExit(85000)
    if ($TimedOut) {
        & (Join-Path $env:WINDIR 'System32\taskkill.exe') /T /F /PID $Process.Id *> $null
        $Process.WaitForExit(5000) | Out-Null
    }
    $Process.Refresh()
    $Exit = if ($TimedOut) { -1 } else { $Process.ExitCode }
    $Elapsed = ([datetime]::UtcNow - $Started).TotalSeconds
    $Verified = $false
    if (-not $TimedOut -and $Exit -eq 0 -and (Test-Path -LiteralPath $Proof)) {
        $ErrorActionPreference = 'Continue'
        & $Baseline verify $Proof *> (Join-Path $Output "$Name.baseline-verify.log")
        $BaselineOK = $LASTEXITCODE -eq 0
        & $Candidate verify $Proof *> (Join-Path $Output "$Name.candidate-verify.log")
        $Verified = $BaselineOK -and $LASTEXITCODE -eq 0
        $ErrorActionPreference = 'Stop'
    }
    $Entry = [ordered]@{date=$Case.Date;curve='ecdlp-64';variant=$Case.Variant;
        wall_seconds=$Elapsed;exit_code=$Exit;timed_out=$TimedOut;verified=$Verified;
        proof=$Proof;background_bn_pid=$BNPid}
    Add-Content -LiteralPath $Results -Value ($Entry | ConvertTo-Json -Compress)
    Write-Log "Finished $Name elapsed_s=$Elapsed exit=$Exit verified=$Verified"
    if (-not $Verified) { throw "Failed solve or verification: $Name" }
}
Write-Log 'Comparison complete; completed=4/4 failures=0'
