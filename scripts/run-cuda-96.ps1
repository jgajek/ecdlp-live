# Run one original signed ECDLP-96 daily target to completion on an NVIDIA GPU.
# The native client checkpoints every five minutes and resumes after its daily
# time budget. This runner does not submit benchmark proofs to the site.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][ValidatePattern('^[A-Za-z0-9_]{1,15}$')][string]$Handle,
    [Parameter(Mandatory = $true)][string]$Date,
    [Parameter(Mandatory = $true)][string]$OutputDirectory,
    [Parameter(Mandatory = $true)][string]$NvrtcBin,
    [ValidateRange(128, 131072)][int]$GpuThreads = 32768,
    [ValidateRange(1, 30)][int]$DpBits = 30,
    [ValidateRange(1, 4000000)][int]$MaxPoints = 4000000,
    [ValidateRange(1, 86400)][int]$SecondsPerAttempt = 86400,
    [ValidateRange(1, 20)][int]$MaxAttempts = 5,
    [ValidateSet('l2', 'legacy')][string]$GpuKernel = 'l2',
    [string]$RebaseBinary,
    [switch]$CheckOnly
)
$ErrorActionPreference = 'Stop'
$null = [datetime]::ParseExact($Date, 'yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture)
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$NvrtcBin = (Resolve-Path -LiteralPath $NvrtcBin).Path
$Version = & $Binary --version
if ($LASTEXITCODE -ne 0 -or $Version -notin @('ecdlp 0.7.13', 'ecdlp 0.7.16')) {
    throw "Expected a tagged v0.7.13 or v0.7.16 executable; got: $Version"
}
if ($GpuKernel -eq 'legacy' -and $Version -ne 'ecdlp 0.7.16') {
    throw 'The legacy CUDA kernel requires the tagged v0.7.16 executable'
}
if (-not (Test-Path -LiteralPath (Join-Path $NvrtcBin 'nvrtc64_120_0.dll'))) {
    throw "NVRTC runtime missing from $NvrtcBin"
}
if ($RebaseBinary) {
    $RebaseBinary = (Resolve-Path -LiteralPath $RebaseBinary).Path
    & $RebaseBinary cuda-rebase --help | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw 'Checkpoint rebasing requires an executable with cuda-rebase support'
    }
}
$BinaryHash = (Get-FileHash -LiteralPath $Binary -Algorithm SHA256).Hash.ToLowerInvariant()
if ($CheckOnly) {
    [pscustomobject]@{ version = $Version; sha256 = $BinaryHash; date = $Date;
        output = $OutputDirectory; nvrtc = $NvrtcBin; gpu_kernel = $GpuKernel } | ConvertTo-Json
    return
}

$null = New-Item -ItemType Directory -Force -Path $OutputDirectory
$OutputDirectory = (Resolve-Path -LiteralPath $OutputDirectory).Path
$Proof = Join-Path $OutputDirectory "ecdlp-96-$Date-proof.json"
$Checkpoint = Join-Path $OutputDirectory "ecdlp-96-$Date-checkpoint.json"
$Status = Join-Path $OutputDirectory 'status.json'
$RebaseReport = Join-Path $OutputDirectory 'rebase-result.json'
if (Test-Path -LiteralPath $RebaseReport) {
    if (-not (Test-Path -LiteralPath $Checkpoint)) {
        throw 'Rebase report exists but active checkpoint is missing; restore the archived checkpoint first'
    }
    $PriorRebase = Get-Content -LiteralPath $RebaseReport -Raw | ConvertFrom-Json
    if ($PriorRebase.dp_bits -ne 30) { throw 'Invalid prior checkpoint rebase report' }
    $DpBits = 30
}
$env:PATH = "$NvrtcBin;$env:PATH"

function Save-Status([string]$Phase, [int]$Attempt, [string]$Detail) {
    [ordered]@{
        schema = 'ecdlp-participant/cuda-96-run/v1'
        updated_utc = [datetime]::UtcNow.ToString('o')
        phase = $Phase
        attempt = $Attempt
        detail = $Detail
        date = $Date
        curve = 'ecdlp-96'
        handle = $Handle
        binary_version = $Version
        binary_sha256 = $BinaryHash
        gpu_threads = $GpuThreads
        gpu_kernel = $GpuKernel
        dp_bits = $DpBits
        max_points = $MaxPoints
        seconds_per_attempt = $SecondsPerAttempt
        proof = $Proof
        checkpoint = $Checkpoint
    } | ConvertTo-Json | Set-Content -LiteralPath $Status -Encoding UTF8
}
function Invoke-Captured([string[]]$Arguments, [string]$Stdout, [string]$Stderr) {
    $Preference = $ErrorActionPreference
    $global:LASTEXITCODE = -1
    try {
        $ErrorActionPreference = 'Continue'
        & $Binary @Arguments 1> $Stdout 2> $Stderr
        return $LASTEXITCODE
    } finally { $ErrorActionPreference = $Preference }
}

try {
    # The short midnight record attempts have priority over this long solve.
    $WaitStart = [datetime]::UtcNow
    do {
        $ActiveSprint = @(Get-CimInstance Win32_Process -Filter "Name = 'ecdlp.exe'" |
            Where-Object { $_.CommandLine -like '*record-sprint*' })
        if ($ActiveSprint.Count -eq 0) { break }
        if (([datetime]::UtcNow - $WaitStart).TotalMinutes -ge 30) {
            throw 'Record sprint still active after 30 minutes; preserving its GPU priority'
        }
        Save-Status 'waiting-for-record-sprint' 0 "$($ActiveSprint.Count) sprint process(es)"
        Start-Sleep -Seconds 5
    } while ($true)

    for ($Attempt = 1; $Attempt -le $MaxAttempts; $Attempt++) {
        if (Test-Path -LiteralPath $Proof) { break }
        $Before = if (Test-Path -LiteralPath $Checkpoint) {
            (Get-Item -LiteralPath $Checkpoint).LastWriteTimeUtc
        } else { [datetime]::MinValue }
        Save-Status 'solving' $Attempt 'Original signed daily target; checkpointed native CUDA rho'
        $Stdout = Join-Path $OutputDirectory "attempt-$Attempt.stdout.log"
        $Stderr = Join-Path $OutputDirectory "attempt-$Attempt.stderr.log"
        $Arguments = @('solve', '--curve', 'ecdlp-96', '--backend', 'cuda',
            '--handle', $Handle, '--date', $Date, '--device', '0',
            '--gpu-threads', "$GpuThreads", '--dp-bits', "$DpBits",
            '--max-points', "$MaxPoints", '--max-seconds', "$SecondsPerAttempt",
            '--checkpoint', $Checkpoint, '--out', $Proof)
        if ($GpuKernel -eq 'legacy') { $Arguments += @('--gpu-kernel', 'legacy') }
        $ExitCode = Invoke-Captured $Arguments $Stdout $Stderr
        if (Test-Path -LiteralPath $Proof) { break }
        if ($RebaseBinary -and $DpBits -lt 30 -and
            (Select-String -LiteralPath $Stderr -SimpleMatch 'distinguished-point storage cap' -Quiet)) {
            Save-Status 'rebasing' $Attempt 'Checkpoint reached point cap; retaining points with 30 distinguished bits'
            $Archive = Join-Path $OutputDirectory "ecdlp-96-$Date-dp$DpBits-archive.json"
            $Rebased = Join-Path $OutputDirectory "ecdlp-96-$Date-dp30-rebased.json"
            if (Test-Path -LiteralPath $Archive) { throw "Checkpoint archive already exists: $Archive" }
            if (Test-Path -LiteralPath $Rebased) { throw "Rebase destination already exists: $Rebased" }
            $RebaseJson = & $RebaseBinary cuda-rebase $Checkpoint --out $Rebased --dp-bits 30
            if ($LASTEXITCODE -ne 0) { throw "Native checkpoint rebase failed with exit $LASTEXITCODE" }
            $RebaseResult = $RebaseJson | ConvertFrom-Json
            if ($RebaseResult.dp_bits -ne 30 -or $RebaseResult.retained_entries -le 0 -or
                $RebaseResult.source_entries -le $RebaseResult.retained_entries) {
                throw 'Native checkpoint rebase reported invalid retention'
            }
            $RebaseJson | Set-Content -LiteralPath $RebaseReport -Encoding UTF8
            Move-Item -LiteralPath $Checkpoint -Destination $Archive
            Move-Item -LiteralPath $Rebased -Destination $Checkpoint
            $DpBits = 30
            Save-Status 'resuming' $Attempt "Rebased checkpoint to 30 DP bits; archived original at $Archive"
            continue
        }
        if ($Attempt -eq $MaxAttempts) { throw "No proof after $MaxAttempts attempts (last exit $ExitCode)" }
        $After = if (Test-Path -LiteralPath $Checkpoint) {
            (Get-Item -LiteralPath $Checkpoint).LastWriteTimeUtc
        } else { [datetime]::MinValue }
        if ($After -le $Before -and $Attempt -ge 3) {
            throw "Solver made no checkpoint progress on attempt $Attempt (exit $ExitCode)"
        }
        Save-Status 'resuming' $Attempt "Solver exited $ExitCode; restarting from its checkpoint"
        Start-Sleep -Seconds 30
    }
    if (-not (Test-Path -LiteralPath $Proof)) { throw 'Solver ended without a proof' }
    $VerifyOut = Join-Path $OutputDirectory 'verify.stdout.log'
    $VerifyErr = Join-Path $OutputDirectory 'verify.stderr.log'
    if ((Invoke-Captured @('verify', $Proof) $VerifyOut $VerifyErr) -ne 0) {
        throw 'Native proof verification failed'
    }
    Save-Status 'verified' $Attempt 'Complete original daily proof; independent audit pending'
} catch {
    Save-Status 'failed' $Attempt $_.Exception.Message
    throw
}
