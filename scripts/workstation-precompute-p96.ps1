# Advance the reusable ECDLP-96 CUDA generator table after the daily ECDLP-96
# solve, and optionally after BN-96 to avoid GPU contention.
# A bounded invocation leaves a checksummed partial table for tomorrow.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$DailyConfig,
    [Parameter(Mandatory = $true)][string]$TableCache,
    [Parameter(Mandatory = $true)][string]$NvrtcBin,
    [ValidateRange(1, 86400)][int]$MaxBuildSeconds = 86400,
    [ValidateRange(1, 86400)][int]$MinBuildSeconds = 1800,
    [ValidateRange(1024, 24564)][int]$MinFreeGpuMiB = 20000,
    [ValidateRange(1, 1440)][int]$CutoffMinutesBeforeMidnight = 35,
    [string]$SerialBn96FromUtcDate,
    [switch]$CampaignMode,
    [string]$GuardTaskNamesCsv,
    [switch]$ScheduledCampaignTrigger,
    [switch]$GenericArithmetic,
    [switch]$AutoTuneBlockInverse,
    [ValidateRange(8, 20)][int]$TuneTableBits = 16,
    [ValidateRange(60, 1800)][int]$TuneBuildSeconds = 600,
    [switch]$PlanOnly
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if ($MinBuildSeconds -gt $MaxBuildSeconds) { throw 'Minimum build time exceeds maximum' }
if ($ScheduledCampaignTrigger -and -not $CampaignMode) {
    throw 'ScheduledCampaignTrigger requires CampaignMode'
}
if ($ScheduledCampaignTrigger -and -not $PlanOnly -and [datetime]::UtcNow.Hour -ne 0) {
    # Two local triggers cover Eastern standard and daylight time. Exactly
    # one fires shortly after 00:00 UTC; the other must do no work.
    Write-Output 'Skipping the non-UTC campaign trigger'
    return
}
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$DailyConfig = (Resolve-Path -LiteralPath $DailyConfig).Path
$NvrtcBin = (Resolve-Path -LiteralPath $NvrtcBin).Path
$TableCache = [IO.Path]::GetFullPath($TableCache)
$cacheDir = Split-Path -Parent $TableCache
$utcDate = [datetime]::UtcNow.Date
$cutoff = $utcDate.AddDays(1).AddMinutes(-$CutoffMinutesBeforeMidnight)
$settings = Get-Content -LiteralPath $DailyConfig -Raw | ConvertFrom-Json
if (-not $settings.submit) { throw 'Daily configuration must submit signed proofs' }
if ($CampaignMode) {
    if ($SerialBn96FromUtcDate) { throw 'Campaign mode cannot wait for serial BN-96' }
    if (-not @($settings.curves).Count -or $settings.curves -contains 'ecdlp-96' -or
        $settings.curves -contains 'bn-96') {
        throw 'Campaign daily configuration must contain short curves, not ECDLP-96 or BN-96'
    }
} elseif ($settings.curves -notcontains 'ecdlp-96') {
    throw 'Daily configuration must submit ECDLP-96'
}
$guardTasks = @()
if ($GuardTaskNamesCsv) {
    if (-not $CampaignMode) { throw 'GuardTaskNamesCsv requires CampaignMode' }
    $guardTasks = @($GuardTaskNamesCsv.Split(',') | ForEach-Object { $_.Trim() })
    if ($guardTasks -contains '' -or
        @($guardTasks | Where-Object { $_ -notmatch '^[A-Za-z0-9_-]+$' }).Count -or
        @($guardTasks | Select-Object -Unique).Count -ne $guardTasks.Count) {
        throw 'Invalid campaign guard task names'
    }
}
$serialBn96 = $false
if ($SerialBn96FromUtcDate) {
    if ($settings.curves -notcontains 'bn-96') { throw 'Serial BN-96 requires BN-96 in the daily configuration' }
    $firstSerialDate = [datetime]::ParseExact($SerialBn96FromUtcDate, 'yyyy-MM-dd',
        [Globalization.CultureInfo]::InvariantCulture)
    $serialBn96 = $utcDate -ge $firstSerialDate
}
$cacheExists = Test-Path -LiteralPath $TableCache
if ($cacheExists -and -not $PlanOnly) {
    # The native command will verify the full cache again. Avoid starting a
    # multi-hour task for a published table.
    Write-Output "Complete table candidate already exists: $TableCache"
    return
}
function Get-GpuFreeMiB {
    $lines = @(& nvidia-smi --id=0 --query-gpu=memory.free --format=csv,noheader,nounits)
    if ($LASTEXITCODE -ne 0 -or $lines.Count -ne 1 -or
        [string]$lines[0] -notmatch '^\s*(\d+)\s*$') {
        throw 'Cannot read RTX workstation GPU free memory'
    }
    return [int]$Matches[1]
}
function Get-ParticipantGpuPids {
    # WDDM may list desktop processes as compute clients. Intersect its live
    # GPU PIDs with this participant's processes, without reading command lines.
    $lines = @(& nvidia-smi --id=0 --query-compute-apps=pid --format=csv,noheader,nounits)
    if ($LASTEXITCODE -ne 0) { throw 'Cannot read active GPU process IDs' }
    $gpuPids = @($lines | ForEach-Object {
        if ([string]$_ -match '^\s*(\d+)\s*$') { [int]$Matches[1] }
    })
    if (-not $gpuPids.Count) { return }
    Get-Process -Name ecdlp -ErrorAction SilentlyContinue |
        Where-Object { $gpuPids -contains $_.Id } |
        ForEach-Object { $_.Id }
}
function Get-DailyLongJobs {
    $json = & $Binary daily status --config $DailyConfig --date $utcDate.ToString('yyyy-MM-dd')
    if ($LASTEXITCODE -ne 0) { throw 'Cannot read the daily ECDLP-96 state' }
    $status = $json | ConvertFrom-Json
    $p96 = @($status.jobs | Where-Object curve -eq 'ecdlp-96')
    if ($p96.Count -ne 1) { throw 'Daily state has no unique ECDLP-96 job' }
    $bn96 = @($status.jobs | Where-Object curve -eq 'bn-96')
    if ($serialBn96 -and $bn96.Count -ne 1) { throw 'Daily state has no unique BN-96 job' }
    return [pscustomobject]@{ P96 = $p96[0]; BN96 = if ($bn96.Count -eq 1) { $bn96[0] } else { $null } }
}
function Get-CampaignJobs {
    $json = & $Binary daily status --config $DailyConfig --date $utcDate.ToString('yyyy-MM-dd')
    if ($LASTEXITCODE -ne 0) { throw 'Cannot read campaign daily state' }
    $status = $json | ConvertFrom-Json
    foreach ($curve in $settings.curves) {
        $jobs = @($status.jobs | Where-Object curve -eq $curve)
        if ($jobs.Count -ne 1) { throw "Campaign daily state has no unique $curve job" }
        $jobs[0]
    }
}
function Get-GuardTaskStates {
    foreach ($name in $guardTasks) {
        $task = Get-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue
        if (-not $task) { throw "Missing campaign guard task: $name" }
        [pscustomobject]@{ name = $name; state = $task.State.ToString() }
    }
}
function Test-DailyJobDone($Job) {
    if (-not $Job -or $Job.process_lock_held) { return $false }
    # A verified proof can be awaiting only network submission or retry.
    if ($Job.status -in @('submitted', 'submission-pending', 'solved')) { return $true }
    # A stopped job with unused budget can be resumed by the daily runner.
    return ($Job.status -eq 'stopped' -and
        [int64]$Job.budget_used_ms -ge 1000 * [int64]$Job.budget_seconds)
}
if ($PlanOnly) {
    $jobs = if ($CampaignMode) { $null } else { Get-DailyLongJobs }
    $campaignJobs = if ($CampaignMode) { @(Get-CampaignJobs) } else { @() }
    $guards = @(Get-GuardTaskStates)
    # Keep the JSON field an array even when PowerShell's pipeline emits no PIDs.
    $participantGpuPids = [int[]]@()
    if ($CampaignMode) { $participantGpuPids = [int[]]@(Get-ParticipantGpuPids) }
    [pscustomobject]@{
        schema = 'ecdlp-participant/p96-precompute-plan/v1'
        utc_date = $utcDate.ToString('yyyy-MM-dd')
        cutoff_utc = $cutoff.ToString('o')
        daily_status = if ($jobs) { $jobs.P96.status } else { $null }
        daily_lock_held = if ($jobs) { [bool]$jobs.P96.process_lock_held } else { $null }
        campaign_mode = [bool]$CampaignMode
        campaign_jobs = @($campaignJobs | ForEach-Object {
            [pscustomobject]@{ curve = $_.curve; status = $_.status;
                lock_held = [bool]$_.process_lock_held; done = Test-DailyJobDone $_ }
        })
        campaign_guards = $guards
        participant_gpu_pids = $participantGpuPids
        serial_bn96 = $serialBn96
        bn96_status = if ($jobs.BN96) { $jobs.BN96.status } else { $null }
        bn96_lock_held = if ($jobs.BN96) { [bool]$jobs.BN96.process_lock_held } else { $null }
        p96_done = if ($jobs) { Test-DailyJobDone $jobs.P96 } else { $null }
        bn96_done = if ($jobs.BN96) { Test-DailyJobDone $jobs.BN96 } else { $null }
        gpu_free_mib = Get-GpuFreeMiB
        cache = $TableCache
        cache_exists = $cacheExists
        max_build_seconds = $MaxBuildSeconds
        min_build_seconds = $MinBuildSeconds
        p96_special = -not [bool]$GenericArithmetic
        autotune_block_inverse = [bool]$AutoTuneBlockInverse
        tune_table_bits = $TuneTableBits
    } | ConvertTo-Json -Compress
    return
}
if (-not (Test-Path -LiteralPath $cacheDir)) {
    New-Item -ItemType Directory -Path $cacheDir -Force | Out-Null
}
$schedulerLog = Join-Path $cacheDir ('ecdlp-96-scheduler-' + $utcDate.ToString('yyyy-MM-dd') + '.log')
function Write-Scheduler([string]$message) {
    Add-Content -LiteralPath $schedulerLog -Encoding utf8 `
        -Value ('{0:o} {1}' -f [datetime]::UtcNow, $message)
}
$lockPath = "$TableCache.scheduler.lock"
$lock = [IO.File]::Open($lockPath, [IO.FileMode]::OpenOrCreate,
    [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
try {
    if ($CampaignMode) {
        Write-Scheduler 'Waiting for the signed short-curve jobs and guard tasks to finish'
    } elseif ($serialBn96) {
        Write-Scheduler 'Waiting for the signed ECDLP-96 and BN-96 jobs to finish'
    } else {
        Write-Scheduler 'Waiting for the signed ECDLP-96 job to finish'
    }
    $lastReport = [datetime]::UtcNow
    while ($true) {
        $now = [datetime]::UtcNow
        if ($now.Date -ne $utcDate -or $now.AddSeconds($MinBuildSeconds + 600) -ge $cutoff) {
            Write-Scheduler 'No safe build window remains'
            Write-Output 'No safe ECDLP-96 table-build window remains today'
            return
        }
        $free = 0
        if ($CampaignMode) {
            $campaignJobs = @(Get-CampaignJobs)
            $guards = @(Get-GuardTaskStates)
            $participantGpuPids = @(Get-ParticipantGpuPids)
            $ready = @($campaignJobs | Where-Object { -not (Test-DailyJobDone $_) }).Count -eq 0 -and
                @($guards | Where-Object state -ne 'Ready').Count -eq 0 -and
                $participantGpuPids.Count -eq 0
        } else {
            $jobs = Get-DailyLongJobs
            $p96 = $jobs.P96
            $bn96 = $jobs.BN96
            $p96Done = Test-DailyJobDone $p96
            $bn96Done = -not $serialBn96 -or (Test-DailyJobDone $bn96)
            $ready = $p96Done -and $bn96Done
        }
        if ($ready) {
            $free = Get-GpuFreeMiB
            if ($free -ge $MinFreeGpuMiB) { break }
        }
        if (($now - $lastReport).TotalMinutes -ge 10) {
            if ($CampaignMode) {
                $pending = @($campaignJobs | Where-Object { -not (Test-DailyJobDone $_) } |
                    ForEach-Object { $_.curve }) -join ','
                $notReady = @($guards | Where-Object state -ne 'Ready' |
                    ForEach-Object { $_.name }) -join ','
                Write-Scheduler "Waiting: campaign_pending=$pending guard_not_ready=$notReady participant_gpu_pids=$($participantGpuPids -join ',') gpu_free_mib=$free"
            } else {
                Write-Scheduler "Waiting: p96=$($p96.status), p96_lock=$($p96.process_lock_held), bn96=$($bn96.status), bn96_lock=$($bn96.process_lock_held), serial_bn96=$serialBn96, gpu_free_mib=$free"
            }
            $lastReport = $now
        }
        Start-Sleep -Seconds 30
    }
    $drive = [IO.Path]::GetPathRoot($TableCache)
    $freeDisk = ([IO.DriveInfo]::new($drive)).AvailableFreeSpace
    if ($freeDisk -lt 80GB) { throw 'Table cache volume needs at least 80 GiB free' }
    $env:Path = "$NvrtcBin;$env:Path"
    if ($GenericArithmetic) {
        Remove-Item Env:ECDLP_CUDA_P96_SPECIAL -ErrorAction SilentlyContinue
    } else {
        $env:ECDLP_CUDA_P96_SPECIAL = '1'
    }
    if ($AutoTuneBlockInverse) {
        # A small, same-geometry ABBA comparison costs public preparation time,
        # not a signed curve solve. Run it once per executable and reuse its
        # verified cache files on later days. If anything fails, retain the
        # ordinary kernel and the resumable public table.
        Remove-Item Env:ECDLP_CUDA_PRECOMP_BLOCK_INV -ErrorAction SilentlyContinue
        $comparison = Join-Path $PSScriptRoot 'compare_cuda_p96_precomp.ps1'
        $binaryHash = (Get-FileHash -LiteralPath $Binary -Algorithm SHA256).Hash
        $tuneName = 'p96-block-inv-' + $binaryHash.Substring(0, 16) +
            '-t' + $TuneTableBits + '-dp20'
        $tuneStem = Join-Path $cacheDir $tuneName
        $completed = @(Get-ChildItem -LiteralPath $cacheDir -Directory -Filter "$tuneName*" |
            Sort-Object LastWriteTimeUtc -Descending |
            Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'summary.json') })
        $summaryPath = if ($completed.Count) {
            Join-Path $completed[0].FullName 'summary.json'
        } else {
            Join-Path $tuneStem 'summary.json'
        }
        $requiredWindow = 4 * $TuneBuildSeconds + $MinBuildSeconds + 900
        $canTune = -not $GenericArithmetic -and
            ($cutoff - [datetime]::UtcNow).TotalSeconds -ge $requiredWindow
        try {
            if (-not $canTune -and -not (Test-Path -LiteralPath $summaryPath)) {
                Write-Scheduler 'Skipping block-inverse comparison: insufficient safe window or generic arithmetic'
            } elseif (-not (Test-Path -LiteralPath $summaryPath)) {
                if (-not (Test-Path -LiteralPath $comparison)) {
                    throw "Block-inverse comparison script missing: $comparison"
                }
                $outDir = if (Test-Path -LiteralPath $tuneStem) {
                    "$tuneStem-$($utcDate.ToString('yyyyMMdd-HHmmss'))"
                } else { $tuneStem }
                Write-Scheduler "Comparing ordinary and cooperative public-table kernels: $outDir"
                & $comparison -Binary $Binary -OutDir $outDir -TableBits $TuneTableBits `
                    -DpBits 20 -GpuThreads 32768 -BuildSeconds $TuneBuildSeconds `
                    -P96Special:$true | Out-Null
                $summaryPath = Join-Path $outDir 'summary.json'
            }
            if (-not $GenericArithmetic -and (Test-Path -LiteralPath $summaryPath)) {
                $summary = Get-Content -LiteralPath $summaryPath -Raw | ConvertFrom-Json
                $order = @($summary.runs | ForEach-Object mode) -join ','
                if ($summary.schema -ne 'ecdlp-participant/p96-precomp-comparison/v1' -or
                    $summary.executable_sha256 -ne $binaryHash -or
                    [int]$summary.table_bits -ne $TuneTableBits -or
                    [int]$summary.dp_bits -ne 20 -or
                    [int]$summary.gpu_threads -ne 32768 -or
                    -not [bool]$summary.p96_special -or
                    $order -ne 'ordinary,cooperative,cooperative,ordinary' -or
                    [double]$summary.ordinary_mean_build_seconds -le 0 -or
                    [double]$summary.cooperative_mean_build_seconds -le 0) {
                    throw "Block-inverse comparison summary failed validation: $summaryPath"
                }
                foreach ($run in $summary.runs) {
                    $cacheName = '{0:D2}-{1}.bin' -f [int]$run.position, $run.mode
                    $cache = Join-Path (Split-Path -Parent $summaryPath) $cacheName
                    $saved = Get-Item -LiteralPath $cache -ErrorAction Stop
                    if ($saved.Length -ne [long]$run.cache_bytes -or
                        (Get-FileHash -LiteralPath $cache -Algorithm SHA256).Hash -ne $run.cache_sha256) {
                        throw "Block-inverse comparison cache failed validation: $cache"
                    }
                }
                $ordinary = [double]$summary.ordinary_mean_build_seconds
                $cooperative = [double]$summary.cooperative_mean_build_seconds
                # Require a five-percent gain to avoid changing the long build
                # on a marginal short diagnostic.
                if ($cooperative -le 0.95 * $ordinary) {
                    $env:ECDLP_CUDA_PRECOMP_BLOCK_INV = '1'
                    Write-Scheduler "Selected cooperative inversion: ordinary=$ordinary cooperative=$cooperative summary=$summaryPath"
                } else {
                    Write-Scheduler "Kept ordinary inversion: ordinary=$ordinary cooperative=$cooperative summary=$summaryPath"
                }
            }
        } catch {
            Remove-Item Env:ECDLP_CUDA_PRECOMP_BLOCK_INV -ErrorAction SilentlyContinue
            Write-Scheduler "Block-inverse comparison failed; using ordinary inversion: $_"
        }
    }
    # Leave ten minutes for the final 16 GiB checksummed snapshot and another
    # 25 minutes before the 23:55 UTC record sprint begins.
    $remaining = [int][Math]::Floor(($cutoff - [datetime]::UtcNow).TotalSeconds) - 600
    $budget = [Math]::Min($MaxBuildSeconds, $remaining)
    if ($budget -lt $MinBuildSeconds) { return }
    if ($CampaignMode) {
        if (@(Get-CampaignJobs | Where-Object { -not (Test-DailyJobDone $_) }).Count -or
            @(Get-GuardTaskStates | Where-Object state -ne 'Ready').Count -or
            @(Get-ParticipantGpuPids).Count) {
            throw 'A campaign job, guard task or participant GPU process became active before launch'
        }
    }
    Write-Scheduler "Starting public-table build: budget_seconds=$budget gpu_free_mib=$free"
    $logBase = Join-Path $cacheDir ('ecdlp-96-build-' + $utcDate.ToString('yyyy-MM-dd'))
    $stdout = "$logBase.stdout.log"
    $stderr = "$logBase.stderr.log"
    $args = @('cuda-prepare-table', '--curve', 'ecdlp-96', '--table-cache',
        ('"' + $TableCache + '"'), '--table-bits', '29', '--dp-bits', '20',
        '--gpu-threads', '32768', '--build-seconds', [string]$budget)
    $process = Start-Process -FilePath $Binary -ArgumentList $args `
        -WorkingDirectory $cacheDir -RedirectStandardOutput $stdout `
        -RedirectStandardError $stderr -WindowStyle Hidden -PassThru
    $hardStop = $cutoff.AddMinutes(15)
    while (-not $process.WaitForExit(30000)) {
        if ([datetime]::UtcNow -ge $hardStop) {
            # Only this process is stopped. The two alternating checksummed
            # snapshots leave the previous complete generation recoverable.
            $process.Kill()
            $process.WaitForExit()
            throw 'Public-table build exceeded the sprint safety cutoff'
        }
    }
    $process.Refresh()
    $exitCode = $process.ExitCode
    if ($exitCode -eq 0 -and (Test-Path -LiteralPath $TableCache)) {
        Write-Scheduler 'Verified complete public table'
        Write-Output "Verified complete ECDLP-96 public table: $TableCache"
        return
    }
    $tail = (Get-Content -LiteralPath $stderr -Tail 30) -join "`n"
    $saved = [regex]::Match($tail, 'Saved partial public generator table: (\d+)/(\d+) endpoints')
    # PowerShell 5.1 can leave ExitCode unset on an asynchronously waited
    # Start-Process handle. The native terminal message and saved snapshot are
    # stronger evidence of the expected budget exit than that nullable value.
    if ($saved.Success -and
        $tail.TrimEnd().EndsWith('Error: public preprocessing reached its build budget; no complete table was promoted') -and
        ((Test-Path -LiteralPath "$TableCache.building-0.state") -or
         (Test-Path -LiteralPath "$TableCache.building-1.state"))) {
        Write-Scheduler "Saved partial public table: $($saved.Groups[1].Value)/$($saved.Groups[2].Value) endpoints"
        Write-Output "Saved ECDLP-96 public-table progress: $($saved.Groups[1].Value) endpoints"
        return
    }
    throw "ECDLP-96 public-table build exited $exitCode; see $stderr"
} catch {
    Write-Scheduler "Error: $_"
    throw
} finally {
    $lock.Dispose()
}
