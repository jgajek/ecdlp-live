# Keep the native daily runner alive on a Windows CUDA workstation. The native
# runner owns round timing, proof verification, submission, and checkpoints.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$Config,
    [Parameter(Mandatory = $true)][string]$NvrtcBin,
    [long]$AffinityMask = 0,
    [switch]$Once
)
$ErrorActionPreference = 'Stop'
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$Config = (Resolve-Path -LiteralPath $Config).Path
$NvrtcBin = (Resolve-Path -LiteralPath $NvrtcBin).Path
if (-not (Test-Path -LiteralPath (Join-Path $NvrtcBin 'nvrtc64_120_0.dll'))) {
    throw "NVRTC is missing from $NvrtcBin"
}
if (-not (Get-ChildItem -LiteralPath $NvrtcBin -Filter 'nvrtc-builtins64_*.dll' -File | Select-Object -First 1)) {
    throw "Matching NVRTC builtins are missing from $NvrtcBin"
}
if ($AffinityMask -lt 0) { throw 'AffinityMask must be nonnegative' }
if ($AffinityMask -ne 0) {
    $SupervisorProcess = [Diagnostics.Process]::GetCurrentProcess()
    $AvailableMask = [long]$SupervisorProcess.ProcessorAffinity
    if (($AffinityMask -band $AvailableMask) -ne $AffinityMask) {
        throw 'AffinityMask includes an unavailable logical processor'
    }
    # Windows passes the supervisor's affinity to its native daily child,
    # which passes it to each solve child, including after a supervisor restart.
    $SupervisorProcess.ProcessorAffinity = [IntPtr]$AffinityMask
}
$Root = Split-Path -Parent $Config
$Log = Join-Path $Root 'runner-supervisor.log'
$Stdout = Join-Path $Root 'runner.stdout.log'
$Stderr = Join-Path $Root 'runner.stderr.log'
$env:PATH = "$NvrtcBin;$env:PATH"

while ($true) {
    $Started = [datetime]::UtcNow
    $Code = -1
    try {
        # PowerShell 5.1 promotes a native process's stderr to a terminating
        # error under ErrorActionPreference=Stop. That can abandon a running
        # solver child. Redirect with Start-Process and wait for its process tree.
        $Runner = Start-Process -FilePath $Binary -ArgumentList @('daily', 'run', '--config', "`"$Config`"") `
            -WorkingDirectory $Root -RedirectStandardOutput $Stdout -RedirectStandardError $Stderr `
            -WindowStyle Hidden -Wait -PassThru
        $Code = $Runner.ExitCode
    } catch {
        Add-Content -LiteralPath $Log -Value "$([datetime]::UtcNow.ToString('o')) exception: $($_.Exception.Message)"
    }
    Add-Content -LiteralPath $Log -Value "$([datetime]::UtcNow.ToString('o')) daily runner exited $Code after $([int]([datetime]::UtcNow - $Started).TotalSeconds) s"
    if ($Once) { break }
    # After a crash, the native runner reopens its state and checkpoints. A
    # short pause also prevents a bad configuration from spinning at full CPU.
    Start-Sleep -Seconds 30
}
