[CmdletBinding()]
param([switch]$ValidateOnly, [switch]$Register)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Root = 'C:\Users\jgaje\ecdlp-live-runtime'
$Daily = Join-Path $Root 'daily'
$Binary = Join-Path $Root 'v0.7.64-staged\cuda\ecdlp-participant-v0.7.64-x86_64-pc-windows-msvc-cuda\ecdlp.exe'
$ExpectedBinaryHash = '0BCD2279925C5A9B315A260194B28E60D4653E5306A73E06F4F88339CEEF50D7'
$NvrtcBin = Join-Path $Root 'nvrtc-12.9.86\nvidia\cuda_nvrtc\bin'
$TaskName = 'ecdlp-live-sprint-2026-12-21'
$OutputRoot = Join-Path $Root 'record-sprint\2026-12-21-v64-six'
$Log = Join-Path $Daily 'sprint-v64-2026-12-21.log'
$Cache64 = 'D:\ecdlp-live-public-tables\ecdlp-64-b29-dp9-fill50-v0.7.64.bin'
$Cache68 = 'D:\ecdlp-live-public-tables\ss-68-b27-dp8-fill50-v0.7.64.bin'
$Specs = @(
    @{ Name = 'small'; Options = @('--cuda-small-curves', '--cuda-52-baby-bits', '26') },
    @{ Name = 'ecdlp-64'; Options = @('--cuda-precomputed-64', '--precomp-table-bits', '29', '--precomp-table-cache', $Cache64) },
    @{ Name = 'ss-68'; Options = @('--cuda-precomputed-68', '--precomp-table-bits', '27', '--precomp-table-cache', $Cache68, '--gpu-threads', '65536') }
)
function Write-Sprint([string]$Message) {
    Add-Content -LiteralPath $Log -Value "$([datetime]::UtcNow.ToString('o')) $Message"
}
function Save-VerifiedProofForDaily([string]$Curve, [int64]$Round, [string]$Source) {
    $Proof = Get-Content -LiteralPath $Source -Raw | ConvertFrom-Json
    if ($Proof.curve_id -ne $Curve -or $Proof.handle -ne 'jgajek' -or
        $Proof.beacon.round -ne $Round -or
        $Proof.message -ne "ecdlp.live|v1|$Curve|$Round|jgajek") {
        throw "Sprint proof identity mismatch for $Curve"
    }
    $StateDir = Join-Path $Daily 'state\jgajek\2026-12-21'
    New-Item -ItemType Directory -Path $StateDir -Force | Out-Null
    $Destination = Join-Path $StateDir "$Curve-$Round-jgajek.json"
    if (Test-Path -LiteralPath $Destination) {
        $Existing = Get-Content -LiteralPath $Destination -Raw | ConvertFrom-Json
        if ($Existing.curve_id -ne $Curve -or $Existing.handle -ne 'jgajek' -or
            $Existing.beacon.round -ne $Round -or
            $Existing.public_key_compressed -ne $Proof.public_key_compressed -or
            $Existing.signature_hex -ne $Proof.signature_hex) {
            throw "Different daily proof already exists for $Curve"
        }
        Write-Sprint "Daily proof already matches verified sprint proof for $Curve"
        return
    }
    $Temporary = Join-Path $StateDir ('.' + $Curve + '-' + $Round + '-' + [guid]::NewGuid().ToString('N') + '.tmp')
    try {
        Copy-Item -LiteralPath $Source -Destination $Temporary -ErrorAction Stop
        Move-Item -LiteralPath $Temporary -Destination $Destination -ErrorAction Stop
    } finally {
        Remove-Item -LiteralPath $Temporary -Force -ErrorAction SilentlyContinue
    }
    Write-Sprint "Saved verified sprint proof for daily recovery: $Destination"
}
function Assert-Staged {
    foreach ($Path in @($Binary, $NvrtcBin, $Cache64, $Cache68)) {
        if (-not (Test-Path -LiteralPath $Path)) { throw "Missing staged resource: $Path" }
    }
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $Binary).Hash -ne $ExpectedBinaryHash) { throw 'Released CUDA binary hash mismatch' }
    if ((& $Binary --version) -ne 'ecdlp 0.7.64') { throw 'Unexpected CUDA binary version' }
    foreach ($Spec in $Specs) {
        $Destination = Join-Path $OutputRoot $Spec.Name
        if (Test-Path -LiteralPath $Destination) { throw "Sprint destination already exists: $Destination" }
    }
}
Assert-Staged
if ($ValidateOnly) {
    Write-Sprint 'Released binary, NVRTC, both public caches and fresh sprint destinations validated'
    exit 0
}
if ($Register) {
    $AtLocal = [datetime]'2026-12-20 18:55:00'
    $ExpectedUtc = [datetime]::SpecifyKind([datetime]'2026-12-20 23:55:00', [DateTimeKind]::Utc)
    if ($AtLocal.ToUniversalTime() -ne $ExpectedUtc) { throw 'Workstation local time is not Eastern Standard Time' }
    $PowerShell = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
    $Action = New-ScheduledTaskAction -Execute $PowerShell -Argument ('-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File "' + $PSCommandPath + '"') -WorkingDirectory $Daily
    $Trigger = New-ScheduledTaskTrigger -Once -At $AtLocal
    $Principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
    $Settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit (New-TimeSpan -Minutes 20) -StartWhenAvailable:$false
    Register-ScheduledTask -TaskName $TaskName -Action $Action -Trigger $Trigger -Principal $Principal -Settings $Settings -Description 'Prearm and directly submit six signed December 21 curve proofs from the RTX 4090' -Force | Out-Null
    Write-Sprint "Registered $TaskName for $($ExpectedUtc.ToString('o'))"
    exit 0
}
$Now = [datetime]::UtcNow
if ($Now -lt [datetime]'2026-12-20 23:54:00' -or $Now -ge [datetime]'2026-12-20 23:59:00') {
    throw "Refusing sprint launch outside pre-round window: $($Now.ToString('o'))"
}
$FreeOutput = & nvidia-smi --query-gpu=memory.free --format=csv,noheader,nounits
if ($LASTEXITCODE -ne 0 -or $FreeOutput -notmatch '^\s*(\d+)') { throw 'Cannot measure available GPU memory' }
$FreeMiB = [int]$Matches[1]
if ($FreeMiB -lt 22000) { throw "Insufficient GPU memory for co-resident sprint: $FreeMiB MiB free (need at least 22000)" }
Write-Sprint "Launching co-resident sprint with $FreeMiB MiB free; leaving the daily runner and its search active"
$env:PATH = $NvrtcBin + ';' + $env:PATH
New-Item -ItemType Directory -Path $OutputRoot -Force | Out-Null
$Children = @()
try {
    foreach ($Spec in $Specs) {
        $Destination = Join-Path $OutputRoot $Spec.Name
        $Arguments = @('record-sprint', '--handle', 'jgajek', '--out-dir', $Destination) + $Spec.Options
        $Stdout = Join-Path $OutputRoot ($Spec.Name + '.stdout.log')
        $Stderr = Join-Path $OutputRoot ($Spec.Name + '.stderr.log')
        $Child = Start-Process -FilePath $Binary -ArgumentList $Arguments -WorkingDirectory $Daily -RedirectStandardOutput $Stdout -RedirectStandardError $Stderr -WindowStyle Hidden -PassThru
        $Children += @{ Name = $Spec.Name; Process = $Child }
        Write-Sprint "Started $($Spec.Name) PID $($Child.Id)"
    }
    $Deadline = [datetime]::UtcNow.AddMinutes(12)
    do {
        $Active = @($Children | Where-Object { -not $_.Process.HasExited })
        if ($Active.Count -eq 0) { break }
        Start-Sleep -Seconds 2
    } while ([datetime]::UtcNow -lt $Deadline)
    $Failed = $false
    foreach ($Child in $Children) {
        if (-not $Child.Process.HasExited) {
            Write-Sprint "Stopping overdue $($Child.Name) PID $($Child.Process.Id)"
            Stop-Process -Id $Child.Process.Id -Force -ErrorAction SilentlyContinue
            $Child.Process.WaitForExit()
            $Failed = $true
        }
        $Child.Process.WaitForExit()
        $ExitCode = $Child.Process.ExitCode
        if ($null -eq $ExitCode) {
            # Start-Process can leave this property unset under Task Scheduler.
            # The saved proof, native verification and accepted receipt below
            # are authoritative for each curve in that case.
            Write-Sprint "$($Child.Name) exit code unavailable; checking outcomes"
        } else {
            Write-Sprint "$($Child.Name) exit $ExitCode"
            if ($ExitCode -ne 0) { $Failed = $true }
        }
    }
    $Round = 35002612
    foreach ($Curve in @('ecdlp-36', 'ss-36', 'ecdlp-52', 'ss-52', 'ecdlp-64', 'ss-68')) {
        $Mode = if ($Curve -eq 'ss-68') { 'ss-68' } elseif ($Curve -eq 'ecdlp-64') { 'ecdlp-64' } else { 'small' }
        $OutcomePath = Join-Path (Join-Path $OutputRoot $Mode) "$Curve-$Round-jgajek-outcome.json"
        $ProofPath = Join-Path (Join-Path $OutputRoot $Mode) "$Curve-$Round-jgajek.json"
        if (-not (Test-Path -LiteralPath $OutcomePath) -or -not (Test-Path -LiteralPath $ProofPath)) {
            Write-Sprint "Missing outcome or proof for $Curve"
            $Failed = $true
            continue
        }
        & $Binary verify $ProofPath *> $null
        if ($LASTEXITCODE -ne 0) { Write-Sprint "Proof verification failed for $Curve"; $Failed = $true; continue }
        try { Save-VerifiedProofForDaily $Curve $Round $ProofPath }
        catch { Write-Sprint "Daily proof handoff failed for $Curve : $($_.Exception.Message)"; $Failed = $true }
        $Outcome = Get-Content -Raw -LiteralPath $OutcomePath | ConvertFrom-Json
        Write-Sprint "$Curve $($Outcome.status) proof=$ProofPath"
        if ($Outcome.status -notin @('under-prior-record', 'accepted-outside-record', 'accepted-without-record-snapshot')) {
            $Failed = $true
        }
    }
    if ($Failed) { throw 'Some sprint proofs or submissions need recovery; inspect saved outcomes and logs' }
    Write-Sprint 'All six signed sprint proofs were directly submitted and reverified'
} catch {
    Write-Sprint "Sprint failed: $($_.Exception.Message)"
    throw
} finally {
    foreach ($Child in @($Children)) {
        if ($null -ne $Child.Process -and -not $Child.Process.HasExited) {
            Stop-Process -Id $Child.Process.Id -Force -ErrorAction SilentlyContinue
            $Child.Process.WaitForExit()
        }
    }
}
