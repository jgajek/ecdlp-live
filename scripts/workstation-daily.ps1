# Keep the native daily runner alive on a Windows CUDA workstation. The native
# runner owns round timing, proof verification, submission, and checkpoints.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$Config,
    [Parameter(Mandatory = $true)][string]$NvrtcBin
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
$Root = Split-Path -Parent $Config
$Log = Join-Path $Root 'runner-supervisor.log'
$Stdout = Join-Path $Root 'runner.stdout.log'
$Stderr = Join-Path $Root 'runner.stderr.log'
$env:PATH = "$NvrtcBin;$env:PATH"

while ($true) {
    $Started = [datetime]::UtcNow
    $Code = -1
    try {
        & $Binary daily run --config $Config 1>> $Stdout 2>> $Stderr
        $Code = $LASTEXITCODE
    } catch {
        Add-Content -LiteralPath $Log -Value "$([datetime]::UtcNow.ToString('o')) exception: $($_.Exception.Message)"
    }
    Add-Content -LiteralPath $Log -Value "$([datetime]::UtcNow.ToString('o')) daily runner exited $Code after $([int]([datetime]::UtcNow - $Started).TotalSeconds) s"
    # After a crash, the native runner reopens its state and checkpoints. A
    # short pause also prevents a bad configuration from spinning at full CPU.
    Start-Sleep -Seconds 30
}
