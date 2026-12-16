param(
    [ValidateSet('high', 'default')][string]$Mode,
    [switch]$PreflightOnly
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$Root = 'C:\Users\jgaje\ecdlp-live-runtime'
$Base = Join-Path $Root 'experiments\ecdlp80-fill-dec15-2026-12-16'
$Directory = Join-Path $Base $Mode
$Log = Join-Path $Root "experiments\ecdlp80-fill-dec15-$Mode-2026-12-16.log"
$Binary = Join-Path $Root 'v0.7.45-staged\cuda\ecdlp-participant-v0.7.45-x86_64-pc-windows-msvc-cuda\ecdlp.exe'
$Launcher = Join-Path $Root 'experiments\workstation-logged-process.ps1'
$Nvrtc = Join-Path $Root 'nvrtc-12.9.86\nvidia\cuda_nvrtc\bin'
$Beacon = Join-Path $Root 'daily\state\jgajek\2026-12-15\beacon.json'
$HighCache = 'D:\ecdlp-live-public-tables\ecdlp-80-b29-dp12-fill75-v0.7.45.bin'
$DefaultCache = Join-Path $Root 'public-tables\ecdlp-80-b29-dp12-v0.7.41-v3.bin'
$BuildLog = Join-Path $Root 'experiments\ecdlp80-fill75-build-2026-12-16.log'
if ($Mode -eq 'high') {
    $Cache = $HighCache
    $CacheHash = '3a3cf6d6f48965b6bc427a0a971e604112afac64e2387545a3d9204fbc319079'
    $Fill = '75'
    $Start = ([datetimeoffset]'2026-12-16T22:25:00Z').UtcDateTime
    $StartEnd = ([datetimeoffset]'2026-12-16T22:30:00Z').UtcDateTime
    $Deadline = ([datetimeoffset]'2026-12-16T22:44:00Z').UtcDateTime
    $MaxSeconds = '900'
} else {
    $Cache = $DefaultCache
    $CacheHash = 'b7cdac7dcd9425c2a3a9c44e00bccb30ad480c89411e2234e12e4633f11cefba'
    $Fill = '50'
    $Start = ([datetimeoffset]'2026-12-16T22:46:00Z').UtcDateTime
    $StartEnd = ([datetimeoffset]'2026-12-16T22:54:00Z').UtcDateTime
    $Deadline = ([datetimeoffset]'2026-12-16T23:16:00Z').UtcDateTime
    $MaxSeconds = '1200'
}

function Log([string]$Message) {
    Add-Content -LiteralPath $Log -Value "$([datetime]::UtcNow.ToString('o')) $Message"
}
trap { Log "FAIL $($_.Exception.Message)"; break }
if ((Get-FileHash -LiteralPath $Binary -Algorithm SHA256).Hash.ToLowerInvariant() -ne
    '7d3c7ba9ce63e2f9fbcec314d76e54cf2f7e77319532da4bdbd8b10feb94f7fc') {
    throw 'Staged CUDA release SHA-256 mismatch'
}
if ((Get-FileHash -LiteralPath $Launcher -Algorithm SHA256).Hash.ToLowerInvariant() -ne
    'd084513ab231d118023545364731bc5fe53300113f8b2ebf3b164706118cad9a') {
    throw 'Workstation launcher SHA-256 mismatch'
}
if ((& $Binary --version) -ne 'ecdlp 0.7.45') { throw 'Release version mismatch' }
if (-not (Test-Path -LiteralPath $Nvrtc)) { throw 'NVRTC directory missing' }
if (-not (Test-Path -LiteralPath $Beacon) -or
    (Get-Content -Raw -LiteralPath $Beacon | ConvertFrom-Json).round -ne 34829812) {
    throw 'December 15 signed beacon or round mismatch'
}
if (-not (Test-Path -LiteralPath $Cache)) { throw "Missing verified public table: $Cache" }
if ((Get-FileHash -LiteralPath $Cache -Algorithm SHA256).Hash.ToLowerInvariant() -ne $CacheHash) {
    throw 'Public table SHA-256 mismatch'
}
if ($Mode -eq 'high' -and
    -not (Select-String -LiteralPath $BuildLog -Pattern "PASS cache=$([regex]::Escape($Cache)) sha256=$CacheHash" -Quiet)) {
    throw 'High-fill table has no successful build record'
}
if ($PreflightOnly) { Write-Output "PREFLIGHT=$Mode pass"; return }

$Now = [datetime]::UtcNow
if ($Now -lt $Start -or $Now -gt $StartEnd) {
    throw "Signed comparison outside guarded $Mode GPU window"
}
if (Test-Path -LiteralPath $Directory) { throw "Comparison directory exists: $Directory" }
if ((Get-ScheduledTask -TaskName 'ecdlp-live-cuda-batch16-check-2026-12-16').State -eq 'Running') {
    Log 'Deferred: CUDA batch16 hardware check is still active'
    return
}
$OtherGpu = @(Get-CimInstance Win32_Process | Where-Object {
    $_.Name -in @('ecdlp.exe', 'candidate.exe', 'candidate32.exe') -and
    $_.CommandLine -match 'cuda-check|cuda-prepare-table|cuda-precomputed|solve --curve (ecdlp-|ss-36|ss-52|ss-68|bn-96)'
})
if ($OtherGpu.Count) {
    Log 'Deferred: another GPU search or check is active'
    return
}

New-Item -ItemType Directory -Path $Directory -Force | Out-Null
. $Launcher
$env:PATH = "$Nvrtc;$env:PATH"
$Proof = Join-Path $Directory 'proof.json'
$Stdout = Join-Path $Directory 'stdout.log'
$Stderr = Join-Path $Directory 'stderr.log'
$Arguments = @('cuda-precomputed', '--curve', 'ecdlp-80', '--handle', 'jgajek',
    '--date', '2026-12-15', '--beacon', $Beacon, '--out', $Proof,
    '--table-cache', $Cache, '--table-bits', '29', '--table-fill-percent', $Fill,
    '--dp-bits', '12', '--gpu-threads', '65536', '--device', '0',
    '--build-seconds', '1', '--max-seconds', $MaxSeconds)
Log "Starting released $Fill%-fill original signed December 15 ECDLP-80 solve"
$Timer = [Diagnostics.Stopwatch]::StartNew()
$Process = Start-LoggedProcess $Binary $Arguments $Stdout $Stderr $Directory
$Remaining = [math]::Min(([int]$MaxSeconds + 90) * 1000,
    [math]::Max(1000, [int](($Deadline - [datetime]::UtcNow).TotalMilliseconds)))
if (-not $Process.WaitForExit($Remaining)) {
    Stop-ProcessTree $Process.Id
    throw "Released $Mode signed solve exceeded guarded deadline"
}
$Timer.Stop()
$Process.Refresh()
if ($Process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $Proof)) {
    Log "NO_PROOF exit=$($Process.ExitCode) elapsed_s=$($Timer.Elapsed.TotalSeconds)"
    return
}
& $Binary verify $Proof *> (Join-Path $Directory 'verify.log')
if ($LASTEXITCODE -ne 0) { throw 'Released verifier rejected comparison proof' }
$Data = Get-Content -Raw -LiteralPath $Proof | ConvertFrom-Json
if ($Data.curve_id -ne 'ecdlp-80' -or $Data.handle -ne 'jgajek' -or
    $Data.beacon.round -ne 34829812 -or $Data.compute_ms -le 0) {
    throw 'Signed comparison proof identity or metrics mismatch'
}
$Hash = (Get-FileHash -LiteralPath $Proof -Algorithm SHA256).Hash.ToLowerInvariant()
Log "PASS fill=$Fill wall_ms=$($Timer.ElapsedMilliseconds) compute_ms=$($Data.compute_ms) proof_sha256=$Hash"
Write-Output "PROOF_SHA256=$Hash"
