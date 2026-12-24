# Validate a production-size v0.7.90 P96 partial cache with the official
# v0.7.93 CUDA binary. The cache path below is an isolated copy: this script
# never writes the scheduled production cache or changes its task action.
[CmdletBinding()]
param([switch]$Run)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$runtime = 'C:\Users\jgaje\ecdlp-live-runtime'
$binary = Join-Path $runtime 'v0.7.93-staged\cuda\ecdlp-participant-v0.7.93-x86_64-pc-windows-msvc-cuda\ecdlp.exe'
$dailyConfig = Join-Path $runtime 'daily\daily-v0.7.82-p96.json'
$nvrtc = Join-Path $runtime 'nvrtc-12.9.86\nvidia\cuda_nvrtc\bin'
$cache = 'D:\ecdlp-public\compat-v93-p96-full.bin'
$oldState = "$cache.building-1.state"
$oldTable = "$cache.building-1.table"
$newState = "$cache.building-0.state"
$newTable = "$cache.building-0.table"
$expectedBinary = '985B41192F0C97DCB011F899810E85ADAE08ECFF2D51956708E8B2400339FA6E'
$expectedState = '7084C5B606C2DCCA3FFD760A4D40C98EFD6257B9A25CC1B3A7A89614A6CCCED9'
$expectedTable = '1F2D0DE931B2DF16D917CD934B865930BC470F862B210437748148DAEFEF4E7C'
$expectedOldIdentity = '4CE7D4246DB693DAA512B5DD13839937C6F7AE07501BE57A6BA073C0D74C974B'
$oldCount = 91658830
$goal = 536870912
$startDate = '2026-12-24'
$latestGpuStartUtc = [datetimeoffset]'2026-12-24T16:18:00Z'
function RequireHash([string]$Path, [string]$Expected) {
    $actual = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
    if ($actual -ne $Expected) { throw "SHA-256 mismatch: $Path" }
    return $actual.ToLowerInvariant()
}
function Header([string]$Path) {
    $stream = [IO.File]::OpenRead($Path)
    try {
        $bytes = New-Object byte[] 56
        $read = 0
        while ($read -lt $bytes.Length) {
            $next = $stream.Read($bytes, $read, $bytes.Length - $read)
            if ($next -eq 0) { throw "Short cache header: $Path" }
            $read += $next
        }
        if ([Text.Encoding]::ASCII.GetString($bytes, 0, 8) -ne 'ECDLPPB1') {
            throw "Unexpected cache header magic: $Path"
        }
        $identity = New-Object byte[] 32
        [Array]::Copy($bytes, 8, $identity, 0, 32)
        return [pscustomobject]@{
            identity = ([BitConverter]::ToString($identity)).Replace('-', '').ToLowerInvariant()
            count = [BitConverter]::ToUInt32($bytes, 40)
            threads = [BitConverter]::ToUInt32($bytes, 44)
            words = [BitConverter]::ToUInt64($bytes, 48)
        }
    } finally { $stream.Dispose() }
}
if (!(Test-Path -LiteralPath $binary -PathType Leaf) -or
    !(Test-Path -LiteralPath $dailyConfig -PathType Leaf) -or
    !(Test-Path -LiteralPath (Join-Path $nvrtc 'nvrtc64_120_0.dll') -PathType Leaf) -or
    !(Test-Path -LiteralPath $oldState -PathType Leaf) -or
    !(Test-Path -LiteralPath $oldTable -PathType Leaf)) {
    throw 'Required binary, configuration, NVRTC or isolated cache is missing'
}
$statusJson = & $binary daily status --config $dailyConfig --date $startDate
if ($LASTEXITCODE -ne 0) { throw 'Daily status failed' }
$status = $statusJson | ConvertFrom-Json
$job = @($status.jobs | Where-Object { $_.curve -eq 'ecdlp-96' })
if ($job.Count -ne 1) { throw 'Daily state has no unique P96 job' }
$task = Get-ScheduledTask -TaskName 'ecdlp-live-p96-public-precompute'
$free = @(& nvidia-smi --id=0 --query-gpu=memory.free --format=csv,noheader,nounits)
if ($LASTEXITCODE -ne 0 -or $free.Count -ne 1 -or [string]$free[0] -notmatch '^\s*(\d+)\s*$') {
    throw 'Cannot read free GPU memory'
}
$freeMiB = [int]$Matches[1]
$liveP96 = @(Get-CimInstance Win32_Process | Where-Object {
    $_.CommandLine -match '(?i)\bsolve\s+--curve\s+ecdlp-96\b'
})
$safe = [datetime]::UtcNow.ToString('yyyy-MM-dd') -eq $startDate -and
    $job[0].status -in @('submitted', 'stopped') -and
    -not [bool]$job[0].process_lock_held -and
    $liveP96.Count -eq 0 -and $task.State.ToString() -eq 'Ready' -and
    $freeMiB -ge 20000 -and
    [datetimeoffset]::UtcNow -lt $latestGpuStartUtc -and
    !(Test-Path -LiteralPath $newState) -and !(Test-Path -LiteralPath $newTable)
$plan = [pscustomobject]@{
    schema = 'ecdlp-participant/p96-full-handoff-check/v1'
    utc = [datetime]::UtcNow.ToString('o')
    daily_status = $job[0].status
    daily_lock_held = [bool]$job[0].process_lock_held
    live_p96_processes = $liveP96.Count
    precompute_task_state = $task.State.ToString()
    gpu_free_mib = $freeMiB
    isolated_old_state = $oldState
    isolated_old_table = $oldTable
    safe = [bool]$safe
}
if (-not $Run) { $plan | ConvertTo-Json -Compress; return }
if (-not $safe) { throw 'Isolated full-size validation is not ready; no GPU work started' }
$binarySha = RequireHash $binary $expectedBinary
$stateSha = RequireHash $oldState $expectedState
$tableSha = RequireHash $oldTable $expectedTable
$oldHeader = Header $oldState
if ($oldHeader.identity -ne $expectedOldIdentity.ToLowerInvariant() -or
    $oldHeader.count -ne $oldCount -or $oldHeader.threads -ne 32768 -or
    $oldHeader.words -ne 3145728) { throw 'Old state identity or geometry changed' }
if ((Get-Item -LiteralPath $oldTable).Length -ne 17179869268) {
    throw 'Old table geometry changed'
}
$logBase = 'D:\ecdlp-public\compat-v93-p96-full-handoff'
$stdout = "$logBase.stdout.log"
$stderr = "$logBase.stderr.log"
if (Test-Path -LiteralPath $stdout) { throw 'Validation output already exists' }
if (Test-Path -LiteralPath $stderr) { throw 'Validation error log already exists' }
$env:Path = "$nvrtc;$env:Path"
$env:ECDLP_CUDA_P96_SPECIAL = '1'
if ([datetimeoffset]::UtcNow -ge $latestGpuStartUtc -or
    (Get-ScheduledTask -TaskName 'ecdlp-live-p96-public-precompute').State.ToString() -ne 'Ready') {
    throw 'The precompute task is starting soon or already running; no GPU work started'
}
$liveP96 = @(Get-CimInstance Win32_Process | Where-Object {
    $_.CommandLine -match '(?i)\bsolve\s+--curve\s+ecdlp-96\b'
})
$freeNow = @(& nvidia-smi --id=0 --query-gpu=memory.free --format=csv,noheader,nounits)
if ($liveP96.Count -ne 0 -or $LASTEXITCODE -ne 0 -or
    $freeNow.Count -ne 1 -or [string]$freeNow[0] -notmatch '^\s*(\d+)\s*$' -or
    [int]$Matches[1] -lt 20000) {
    throw 'P96 resumed or GPU memory changed; no GPU work started'
}
$arguments = @('cuda-prepare-table', '--curve', 'ecdlp-96',
    '--table-cache', ('"' + $cache + '"'), '--table-bits', '29',
    '--dp-bits', '20', '--gpu-threads', '32768', '--build-seconds', '10')
$process = Start-Process -FilePath $binary -ArgumentList $arguments `
    -WindowStyle Hidden -RedirectStandardOutput $stdout `
    -RedirectStandardError $stderr -PassThru
$hardStop = [datetime]::UtcNow.AddMinutes(7)
while (-not $process.WaitForExit(30000)) {
    if ([datetime]::UtcNow -ge $hardStop) {
        # Only this isolated validation process is stopped. The copied old
        # snapshot is in the other slot and remains recoverable.
        $process.Kill()
        $process.WaitForExit()
        throw "Validation exceeded its seven-minute safety limit: PID $($process.Id)"
    }
}
$log = Get-Content -LiteralPath $stderr -Raw
if ($log -notmatch "Recovered partial public generator table: $oldCount/$goal endpoints" -or
    $log -notmatch "Saved partial public generator table: (\d+)/$goal endpoints" -or
    -not $log.TrimEnd().EndsWith('Error: public preprocessing reached its build budget; no complete table was promoted')) {
    throw "Expected recover-and-save evidence missing; inspect $stderr"
}
$savedMatches = [regex]::Matches($log, "Saved partial public generator table: (\d+)/$goal endpoints")
$newCount = [int]$savedMatches[$savedMatches.Count - 1].Groups[1].Value
if ($newCount -le $oldCount -or !(Test-Path -LiteralPath $newState) -or
    !(Test-Path -LiteralPath $newTable)) { throw 'No advanced isolated snapshot was saved' }
if ((RequireHash $oldState $expectedState) -ne $stateSha -or
    (RequireHash $oldTable $expectedTable) -ne $tableSha) {
    throw 'Old isolated snapshot changed'
}
$newHeader = Header $newState
if ($newHeader.count -ne $newCount -or
    $newHeader.identity -eq $oldHeader.identity -or
    $newHeader.threads -ne $oldHeader.threads -or
    $newHeader.words -ne $oldHeader.words) {
    throw 'New snapshot has unexpected identity or geometry'
}
if ((Get-Item -LiteralPath $newTable).Length -ne 17179869268) {
    throw 'New table has the wrong byte length'
}
[pscustomobject]@{
    schema = 'ecdlp-participant/p96-full-handoff-result/v1'
    binary_sha256 = $binarySha
    recovered_count = $oldCount
    saved_count = $newCount
    old_identity = $oldHeader.identity
    new_identity = $newHeader.identity
    old_state_sha256 = $stateSha
    old_table_sha256 = $tableSha
    new_state_sha256 = (Get-FileHash -LiteralPath $newState -Algorithm SHA256).Hash.ToLowerInvariant()
    new_table_sha256 = (Get-FileHash -LiteralPath $newTable -Algorithm SHA256).Hash.ToLowerInvariant()
    stderr_sha256 = (Get-FileHash -LiteralPath $stderr -Algorithm SHA256).Hash.ToLowerInvariant()
} | ConvertTo-Json -Compress
