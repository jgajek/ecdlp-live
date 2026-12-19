$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Root = 'C:\Users\jgaje\ecdlp-live-runtime'
$Candidate = Join-Path $Root 'candidates\cuda96-cios-2026-12-18'
$Run = Join-Path $Candidate 'cuda96-cios-matched64.ps1'
$Log = Join-Path $Candidate 'matched64.watch.log'
$Deadline = [datetime]::UtcNow.AddHours(26)
try {
    if (-not (Test-Path -LiteralPath $Run)) { throw 'Matched runner missing' }
    'Waiting for both signed CPU trials to finish.' | Set-Content -Encoding UTF8 -LiteralPath $Log
    while ([datetime]::UtcNow -lt $Deadline) {
        $Now = [datetime]::UtcNow
        $SafeWindow = ($Now.Hour -ge 1 -and $Now.Hour -lt 23) -or ($Now.Hour -eq 23 -and $Now.Minute -lt 30)
        $CpuTasksFinished = (Get-ScheduledTask -TaskName 'ecdlp-live-cpu80-batch1024-2026-12-17').State -ne 'Running' -and
            (Get-ScheduledTask -TaskName 'ecdlp-live-cpu80-four-product-2026-12-17').State -ne 'Running'
        $Processes = @(Get-CimInstance Win32_Process -Filter "name = 'ecdlp.exe'")
        $CpuSolves = @($Processes | Where-Object { $_.CommandLine -match ' solve ' -and $_.CommandLine -notmatch '--backend cuda' })
        $OtherGpu = @($Processes | Where-Object {
            $_.CommandLine -match ' solve ' -and $_.CommandLine -match '--backend cuda' -and
            -not ($_.CommandLine -match 'solve --curve bn-96' -and $_.CommandLine -match '--date 2026-12-(18|19)')
        })
        if ($SafeWindow -and $CpuTasksFinished -and $CpuSolves.Count -eq 0 -and $OtherGpu.Count -eq 0) {
            "Starting full signed ECDLP-64 pairs at $($Now.ToString('o'))." | Add-Content -Encoding UTF8 -LiteralPath $Log
            & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $Run
            $Code = $LASTEXITCODE
            "Matched runner exit code: $Code" | Add-Content -Encoding UTF8 -LiteralPath $Log
            exit $Code
        }
        Start-Sleep -Seconds 60
    }
    throw 'No safe comparison slot appeared within 26 hours'
} catch {
    $_ | Out-String | Add-Content -Encoding UTF8 -LiteralPath $Log
    exit 1
}
