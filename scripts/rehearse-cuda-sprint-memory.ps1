# Prepare the three independent sprint modes at once, measure VRAM, then stop.
# A dry operational check: the children wait for the next signed round and are
# always stopped before it. Use a fresh output directory for each invocation.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$Cache64,
    [Parameter(Mandatory = $true)][string]$Cache68,
    [Parameter(Mandatory = $true)][string]$NvrtcBin,
    [Parameter(Mandatory = $true)][string]$Handle,
    [Parameter(Mandatory = $true)][string]$OutputDirectory,
    [int]$TableBits64 = 29,
    [int]$TableBits68 = 28,
    [int]$GpuThreads = 65536
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$MinutesToMidnight = ([datetime]::UtcNow.Date.AddDays(1) - [datetime]::UtcNow).TotalMinutes
if ($MinutesToMidnight -lt 30) { throw 'Refusing rehearsal within 30 minutes of UTC midnight' }
foreach ($Path in @($Binary, $Cache64, $Cache68, $NvrtcBin)) {
    if (-not (Test-Path -LiteralPath $Path)) { throw "Missing staged resource: $Path" }
}
if (Test-Path -LiteralPath $OutputDirectory) { throw "Output already exists: $OutputDirectory" }
New-Item -ItemType Directory -Path $OutputDirectory | Out-Null
$env:PATH = "$NvrtcBin;$env:PATH"
$Specs = @(
    @{ Name = 'small'; Options = @('--cuda-small-curves', '--cuda-52-baby-bits', '26') },
    @{ Name = 'ecdlp-64'; Options = @('--cuda-precomputed-64', '--precomp-table-bits', "$TableBits64", '--precomp-table-cache', $Cache64, '--gpu-threads', "$GpuThreads") },
    @{ Name = 'ss-68'; Options = @('--cuda-precomputed-68', '--precomp-table-bits', "$TableBits68", '--precomp-table-cache', $Cache68, '--gpu-threads', "$GpuThreads") }
)
$Children = @()
$Success = $false
try {
    foreach ($Spec in $Specs) {
        $Destination = Join-Path $OutputDirectory $Spec.Name
        New-Item -ItemType Directory -Path $Destination | Out-Null
        $Arguments = @('record-sprint', '--handle', $Handle, '--out-dir', $Destination) + $Spec.Options
        $Child = Start-Process -FilePath $Binary -ArgumentList $Arguments -WorkingDirectory $Destination `
            -RedirectStandardOutput (Join-Path $OutputDirectory ($Spec.Name + '.stdout.log')) `
            -RedirectStandardError (Join-Path $OutputDirectory ($Spec.Name + '.stderr.log')) `
            -WindowStyle Hidden -PassThru
        $Children += @{ Name = $Spec.Name; Process = $Child }
        Write-Output "Started $($Spec.Name) PID $($Child.Id)"
    }
    $Deadline = [datetime]::UtcNow.AddMinutes(5)
    do {
        foreach ($Child in $Children) {
            if ($Child.Process.HasExited) { throw "$($Child.Name) exited before preparation completed: $($Child.Process.ExitCode)" }
        }
        $Ready = @($Children | Where-Object {
            $Log = Join-Path $OutputDirectory ($_.Name + '.stderr.log')
            (Test-Path -LiteralPath $Log) -and
                ((Get-Content -LiteralPath $Log -Raw) -match 'Public parameter preparation complete')
        })
        if ($Ready.Count -eq $Children.Count) { break }
        Start-Sleep -Seconds 2
    } while ([datetime]::UtcNow -lt $Deadline)
    if ($Ready.Count -ne $Children.Count) { throw "Only $($Ready.Count) of $($Children.Count) modes prepared" }
    Start-Sleep -Seconds 5
    $Memory = & nvidia-smi --query-gpu=memory.total,memory.used,memory.free,utilization.gpu --format=csv,noheader,nounits
    if ($LASTEXITCODE -ne 0) { throw 'nvidia-smi failed' }
    $Result = [ordered]@{
        utc = [datetime]::UtcNow.ToString('o')
        binary_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $Binary).Hash.ToLowerInvariant()
        table_bits_64 = $TableBits64
        table_bits_68 = $TableBits68
        modes = @($Children | ForEach-Object { $_.Name })
        memory_csv = $Memory
    }
    $Result | ConvertTo-Json -Compress | Set-Content -LiteralPath (Join-Path $OutputDirectory 'meta.json') -Encoding UTF8
    Write-Output "Co-resident GPU memory: $Memory"
    $Success = $true
} catch {
    Write-Output "Rehearsal failed: $($_.Exception.Message)"
    foreach ($Child in $Children) {
        $Log = Join-Path $OutputDirectory ($Child.Name + '.stderr.log')
        if (Test-Path -LiteralPath $Log) { Get-Content -LiteralPath $Log -Tail 8 }
    }
} finally {
    foreach ($Child in $Children) {
        if (-not $Child.Process.HasExited) {
            Stop-Process -Id $Child.Process.Id -Force -ErrorAction SilentlyContinue
        }
        $Child.Process.WaitForExit()
        Write-Output "Stopped $($Child.Name) PID $($Child.Process.Id)"
    }
}
if (-not $Success) { exit 1 }
