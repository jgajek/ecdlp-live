# Preload certified SS-128 field logs before a UTC round. The daily runner owns
# the same proof path and submits the resulting verified proof after lock release.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Binary,
    [Parameter(Mandatory = $true)][string]$Config,
    [Parameter(Mandatory = $true)][ValidatePattern('^\d{4}-\d{2}-\d{2}$')][string]$Date,
    [ValidateRange(1, 86400)][int]$PreloadSeconds = 600,
    [ValidateRange(1, 86400)][int]$BeaconWaitSeconds = 1800,
    [ValidateRange(1, 86400)][int]$MaxSeconds = 3600,
    [long]$AffinityMask = 0,
    [switch]$PlanOnly
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if ($AffinityMask -lt 0) { throw 'AffinityMask must be nonnegative' }
if ($AffinityMask -ne 0) {
    $SupervisorProcess = [Diagnostics.Process]::GetCurrentProcess()
    $AvailableMask = [long]$SupervisorProcess.ProcessorAffinity
    if (($AffinityMask -band $AvailableMask) -ne $AffinityMask) {
        throw 'AffinityMask includes an unavailable logical processor'
    }
}
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$Config = (Resolve-Path -LiteralPath $Config).Path
function Resolve-ConfiguredPath([string]$Value) {
    if (-not [IO.Path]::IsPathRooted($Value)) {
        $Value = Join-Path (Split-Path -Parent $Config) $Value
    }
    return (Resolve-Path -LiteralPath $Value).Path
}
$Date = [datetime]::ParseExact($Date, 'yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture).ToString('yyyy-MM-dd')
$settings = Get-Content -LiteralPath $Config -Raw | ConvertFrom-Json
if ($settings.curves -notcontains 'ss-128' -or -not $settings.handle) {
    throw 'Daily configuration must include ss-128 and a handle'
}
$field = $settings.field_logs.'ss-128'
if (-not $field -or -not $field.logs -or -not $field.descent_directory -or -not $field.trials) {
    throw 'Daily configuration needs certified SS-128 logs, cache and trial count'
}
$logs = Resolve-ConfiguredPath ([string]$field.logs)
$extension = if ($field.log_extension) { Resolve-ConfiguredPath ([string]$field.log_extension) } else { $null }
$descent = Resolve-ConfiguredPath ([string]$field.descent_directory)
$stateRoot = [string]$settings.state_dir
if (-not $stateRoot) { throw 'Daily configuration needs state_dir' }
if (-not [IO.Path]::IsPathRooted($stateRoot)) {
    $stateRoot = Join-Path (Split-Path -Parent $Config) $stateRoot
}
$status = & $Binary daily status --config $Config --date $Date | ConvertFrom-Json
if ($LASTEXITCODE -ne 0 -or $status.handle -ne $settings.handle -or $status.round -le 0) {
    throw 'Could not establish the signed daily round and handle'
}
$dir = Join-Path (Join-Path $stateRoot $settings.handle) $Date
$proof = Join-Path $dir "ss-128-$($status.round)-$($settings.handle).json"
$plan = [pscustomobject]@{
    schema = 'ecdlp-participant/ss128-preload-plan/v1'
    date = $Date
    round = $status.round
    handle = $settings.handle
    binary = $Binary
    proof = $proof
    logs = $logs
    log_extension = $extension
    descent_directory = $descent
    trials = [uint64]$field.trials
    threads = [int]$settings.threads
    preload_seconds = $PreloadSeconds
    beacon_wait_seconds = $BeaconWaitSeconds
    max_seconds = $MaxSeconds
    affinity_mask = $AffinityMask
}
if ($plan.threads -lt 1 -or $plan.trials -lt 1) { throw 'Invalid SS-128 resource settings' }
if ($PlanOnly) { $plan | ConvertTo-Json -Compress; return }

New-Item -ItemType Directory -Path $dir -Force | Out-Null
$stdout = Join-Path $dir 'ss-128-preload.stdout.log'
$stderr = Join-Path $dir 'ss-128-preload.stderr.log'
if (Test-Path -LiteralPath $proof) {
    & $Binary verify $proof | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Existing proof failed verification: $proof" }
    Write-Output "Existing verified SS-128 proof: $proof"
    return
}
if ($AffinityMask -ne 0) {
    # The native preloader inherits this mask from its PowerShell parent.
    $SupervisorProcess.ProcessorAffinity = [IntPtr]$AffinityMask
}
function Quote([string]$value) {
    if ($value.Contains('"')) { throw 'Paths with double quotes are unsupported' }
    return '"' + $value + '"'
}
$arguments = @(
    'solve', '--curve', 'ss-128', '--handle', (Quote $settings.handle), '--date', $Date,
    '--backend', 'auto', '--field-logs', (Quote $logs), '--sieve-descent', (Quote $descent),
    '--threads', [string]$plan.threads, '--sieve-trials', [string]$plan.trials,
    '--preload-field-logs', '--preload-seconds', [string]$PreloadSeconds,
    '--beacon-wait-seconds', [string]$BeaconWaitSeconds,
    '--max-seconds', [string]$MaxSeconds, '--out', (Quote $proof)
)
if ($extension) { $arguments += @('--log-extension', (Quote $extension)) }
$process = Start-Process -FilePath $Binary -ArgumentList $arguments `
    -WorkingDirectory (Split-Path -Parent $Config) -RedirectStandardOutput $stdout `
    -RedirectStandardError $stderr -WindowStyle Hidden -Wait -PassThru
if ($process.ExitCode -ne 0) {
    throw "SS-128 preloader exited $($process.ExitCode); see $stderr"
}
if (-not (Test-Path -LiteralPath $proof)) { throw "Preloader exited without proof: $proof" }
& $Binary verify $proof | Out-Null
if ($LASTEXITCODE -ne 0) { throw "Preloader proof failed verification: $proof" }
Write-Output "Verified SS-128 proof ready for daily submission: $proof"
