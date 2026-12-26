# Wait for a completed public ECDLP-96 table, then run one signed daily job.
# The native daily runner owns beacon verification, proof recovery and submission.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$TemplateConfig,
    [Parameter(Mandatory = $true)][string]$TableCache,
    [Parameter(Mandatory = $true)][string]$NvrtcBin,
    [Parameter(Mandatory = $true)][string]$Root,
    [ValidateRange(10, 300)][int]$PollSeconds = 60,
    [switch]$PlanOnly
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$TemplateConfig = (Resolve-Path -LiteralPath $TemplateConfig).Path
$NvrtcBin = (Resolve-Path -LiteralPath $NvrtcBin).Path
$TableCache = [IO.Path]::GetFullPath($TableCache)
$Root = [IO.Path]::GetFullPath($Root)
if (-not (Test-Path -LiteralPath (Join-Path $NvrtcBin 'nvrtc64_120_0.dll'))) {
    throw 'NVRTC runtime is missing'
}
$template = Get-Content -LiteralPath $TemplateConfig -Raw | ConvertFrom-Json
if ($template.schema -ne 'ecdlp-participant/daily-config/v1' -or
    -not $template.submit -or -not $template.handle -or
    -not @($template.curves).Count) {
    throw 'Expected a submitting daily profile with an explicit handle'
}
$expectedBytes = 17179869268L # v3, 2^29 endpoints at 50% occupancy
$env:PATH = "$NvrtcBin;$env:PATH"
$smi = (Get-Command nvidia-smi.exe -ErrorAction Stop).Source
function Get-DailyWindow([datetime]$nowUtc) {
    if ($nowUtc.Kind -ne [DateTimeKind]::Utc) { throw 'Expected a UTC timestamp' }
    $day = $nowUtc.Date
    $cutoff = $day.AddDays(1).AddMinutes(-20)
    $seconds = [int][math]::Floor(($cutoff - $nowUtc).TotalSeconds) - 180
    [pscustomobject]@{
        date = $day.ToString('yyyy-MM-dd')
        cutoff = $cutoff
        search_seconds = $seconds
        eligible = ($seconds -ge 300)
    }
}
function Get-Readiness {
    $window = Get-DailyWindow ([datetime]::UtcNow)
    $builders = @(Get-CimInstance Win32_Process -Filter "Name='ecdlp.exe'" |
        Where-Object { $_.CommandLine -match '(?i)\bcuda-prepare-table\b' -and
            $_.CommandLine -match '(?i)--curve\s+ecdlp-96(?:\s|$)' } |
        Select-Object -ExpandProperty ProcessId)
    $cache = Get-Item -LiteralPath $TableCache -ErrorAction SilentlyContinue
    $freeLines = & $smi --query-gpu=memory.free --format=csv,noheader,nounits --id=0
    $smiCode = $LASTEXITCODE
    $freeLine = @($freeLines)[0]
    if ($smiCode -ne 0 -or $freeLine -notmatch '^\s*(\d+)\s*$') {
        throw 'Could not read NVIDIA device 0 free memory'
    }
    $free = [int]$Matches[1]
    [pscustomobject]@{
        schema = 'ecdlp-participant/p96-postbuild-plan/v1'
        utc_date = $window.date
        cutoff_utc = $window.cutoff.ToString('o')
        daily_window_open = $window.eligible
        table_cache = $TableCache
        cache_bytes = if ($cache) { [long]$cache.Length } else { $null }
        builder_pids = $builders
        gpu_free_mib = $free
        ready = [bool]($cache -and $cache.Length -eq $expectedBytes -and
            $builders.Count -eq 0 -and $free -ge 20000)
    }
}
$plan = Get-Readiness
if ($PlanOnly) {
    $plan | ConvertTo-Json -Compress -Depth 4
    return
}
[IO.Directory]::CreateDirectory($Root) | Out-Null
$lockPath = Join-Path $Root 'postbuild.lock'
$lock = [IO.File]::Open($lockPath, [IO.FileMode]::OpenOrCreate,
    [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
try {
    $log = Join-Path $Root 'postbuild-watcher.log'
    function Write-Log([string]$message) {
        Add-Content -LiteralPath $log -Value "$([datetime]::UtcNow.ToString('o')) $message"
    }
    Write-Log 'Waiting for the complete verified public table'
    while ($true) {
        # The public table may take more than one day to build. Select the
        # target round only after it is complete and the daily window is open.
        $window = Get-DailyWindow ([datetime]::UtcNow)
        if ($plan.ready -and $window.eligible) { break }
        if ($plan.builder_pids.Count -eq 0 -and $null -eq $plan.cache_bytes) {
            Write-Log 'Builder stopped without publishing a complete table'
            throw 'Public table is absent and no ECDLP-96 builder is running'
        }
        if ($plan.builder_pids.Count -eq 0 -and
            $null -ne $plan.cache_bytes -and $plan.cache_bytes -ne $expectedBytes) {
            throw 'Published table has an unexpected length'
        }
        Start-Sleep -Seconds $PollSeconds
        $plan = Get-Readiness
    }
    $date = $window.date
    $cutoff = $window.cutoff
    $seconds = $window.search_seconds
    Write-Log "Complete public table ready; selecting signed $date round"
    $dateRoot = Join-Path $Root $date
    [IO.Directory]::CreateDirectory($dateRoot) | Out-Null
    $configPath = Join-Path $dateRoot 'daily-p96.json'
    if (-not (Test-Path -LiteralPath $configPath)) {
        $config = Get-Content -LiteralPath $TemplateConfig -Raw | ConvertFrom-Json
        function Set-Field([object]$value, [string]$name, [object]$fieldValue) {
            $value | Add-Member -NotePropertyName $name -NotePropertyValue $fieldValue -Force
        }
        Set-Field $config 'curves' @('ecdlp-96')
        Set-Field $config 'alternate_curves' @('ecdlp-96')
        Set-Field $config 'backend' 'cuda'
        Set-Field $config 'curve_backends' ([pscustomobject]@{})
        Set-Field $config 'curve_max_seconds' ([pscustomobject]@{ 'ecdlp-96' = $seconds })
        Set-Field $config 'max_seconds_per_curve' $seconds
        Set-Field $config 'curve_dp_bits' ([pscustomobject]@{})
        Set-Field $config 'cuda_orbits' ([pscustomobject]@{})
        Set-Field $config 'prepared' ([pscustomobject]@{ 'ecdlp-96' = [pscustomobject]@{
            table_cache = $TableCache
            table_bits = 29
            table_fill_percent = 50
            dp_bits = 20
            gpu_threads = 32768
            build_seconds = 1
            search_seconds = $seconds
        } })
        Set-Field $config 'field_logs' ([pscustomobject]@{})
        Set-Field $config 'state_dir' 'state'
        Set-Field $config 'beacon_wait_seconds' 120
        Set-Field $config 'submit' $true
        Set-Field $config 'cuda_p96_special' $false
        $temp = "$configPath.tmp-$PID"
        [IO.File]::WriteAllText($temp, ($config | ConvertTo-Json -Depth 12),
            [Text.UTF8Encoding]::new($false))
        Move-Item -LiteralPath $temp -Destination $configPath
    }
    $saved = Get-Content -LiteralPath $configPath -Raw | ConvertFrom-Json
    $prepared = $saved.prepared.'ecdlp-96'
    if ($saved.handle -ne $template.handle -or
        @($saved.curves).Count -ne 1 -or $saved.curves[0] -ne 'ecdlp-96' -or
        $saved.backend -ne 'cuda' -or $saved.state_dir -ne 'state' -or
        -not $saved.submit -or $prepared.table_cache -ne $TableCache -or
        $prepared.table_bits -ne 29 -or $prepared.table_fill_percent -ne 50 -or
        $prepared.dp_bits -ne 20 -or $prepared.gpu_threads -ne 32768 -or
        $prepared.build_seconds -ne 1 -or
        $prepared.search_seconds -lt 1 -or $prepared.search_seconds -gt 86400) {
        throw 'Saved P96 daily profile does not match the requested solve'
    }
    & $Binary daily status --config $configPath | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Native daily profile validation failed' }
    $statePath = Join-Path $dateRoot ('state\' + $template.handle + '\' + $date + '\status.json')
    for ($runAttempt = 0; $runAttempt -lt 3; $runAttempt++) {
        # Reapply the UTC cutoff before every launch, including a retry after
        # an early crash or a restart of this scheduled watcher.
        $remainingNow = [int][math]::Floor(($cutoff - [datetime]::UtcNow).TotalSeconds) - 180
        if ($remainingNow -lt 300) { break }
        $current = Get-Content -LiteralPath $configPath -Raw | ConvertFrom-Json
        if ([int]$current.prepared.'ecdlp-96'.search_seconds -gt $remainingNow) {
            $current.prepared.'ecdlp-96'.search_seconds = $remainingNow
            $temp = "$configPath.tmp-$PID"
            [IO.File]::WriteAllText($temp, ($current | ConvertTo-Json -Depth 12),
                [Text.UTF8Encoding]::new($false))
            [IO.File]::Replace($temp, $configPath, "$configPath.previous")
        }
        Write-Log "Starting signed $date ECDLP-96 attempt $($runAttempt + 1) with at most $remainingNow seconds before cutoff"
        $stdout = Join-Path $dateRoot "runner-$runAttempt.stdout.log"
        $stderr = Join-Path $dateRoot "runner-$runAttempt.stderr.log"
        $child = Start-Process -FilePath $Binary -ArgumentList @(
            'daily', 'run', '--once', '--config', ('"' + $configPath + '"')) `
            -WorkingDirectory $dateRoot -RedirectStandardOutput $stdout `
            -RedirectStandardError $stderr -WindowStyle Hidden -PassThru -Wait
        $job = @()
        for ($attempt = 0; $attempt -lt 3; $attempt++) {
            if (Test-Path -LiteralPath $statePath) {
                $state = Get-Content -LiteralPath $statePath -Raw | ConvertFrom-Json
                $job = @($state.jobs | Where-Object curve -eq 'ecdlp-96')
                if ($state.date -eq $date -and $job.Count -eq 1 -and
                    $job[0].status -eq 'submitted' -and $job[0].receipt.ok) {
                    Write-Log "Submitted signed ECDLP-96 proof $($job[0].receipt.submission.id)"
                    [pscustomobject]@{ date = $date; status = 'submitted';
                        proof_id = $job[0].receipt.submission.id } |
                        ConvertTo-Json -Compress
                    return
                }
                if ($job.Count -eq 1 -and $job[0].status -in @('solved', 'submission_pending')) {
                    $retryOut = Join-Path $dateRoot "retry-$runAttempt-$attempt.stdout.log"
                    $retryErr = Join-Path $dateRoot "retry-$runAttempt-$attempt.stderr.log"
                    Start-Process -FilePath $Binary -ArgumentList @(
                        'daily', 'retry', '--config', ('"' + $configPath + '"'),
                        '--date', $date) -WorkingDirectory $dateRoot `
                        -RedirectStandardOutput $retryOut -RedirectStandardError $retryErr `
                        -WindowStyle Hidden -Wait | Out-Null
                    continue
                }
            }
            break
        }
        $remainingMs = if ($job.Count -eq 1) {
            [long]$saved.max_seconds_per_curve * 1000 - [long]$job[0].budget_used_ms
        } else { 0 }
        Write-Log "Signed attempt exited $($child.ExitCode); remaining_budget_ms=$remainingMs"
        if ($remainingMs -lt 300000 -or
            [datetime]::UtcNow -ge $cutoff.AddMinutes(-5) -or
            $runAttempt -eq 2) {
            break
        }
        # A short native or machine failure may leave most of the reserved
        # budget intact. The daily state and proof lock prevent duplicate work.
        Start-Sleep -Seconds 30
    }
    Write-Log 'Signed P96 attempt did not submit within the safe window'
    throw "No accepted P96 receipt; inspect $statePath and $stderr"
} finally {
    $lock.Dispose()
}
