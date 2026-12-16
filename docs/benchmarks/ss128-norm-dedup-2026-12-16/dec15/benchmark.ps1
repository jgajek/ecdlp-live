$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Root = 'C:\Users\jgaje\ecdlp-live-runtime'
$Dir = Join-Path $Root 'experiments\ss128-norm-dedup-dec15'
$Baseline = Join-Path $Dir 'baseline.exe'
$Candidate = Join-Path $Dir 'candidate.exe'
$Config = Get-Content -Raw (Join-Path $Root 'daily-ss128\daily-v0.7.37.json') | ConvertFrom-Json
$Logs = $Config.field_logs.'ss-128'.logs
$Template = $Config.field_logs.'ss-128'.descent_directory
$Beacon = Join-Path $Root 'daily\state\jgajek\2026-12-15\beacon.json'
$Failure = Join-Path $Dir 'failure.log'
trap { Add-Content -LiteralPath $Failure -Value "$([datetime]::UtcNow.ToString('o')) $($_ | Out-String)"; break }
if ((Get-FileHash $Baseline -Algorithm SHA256).Hash -ne '16AEE91268523B4DD137392D113A1E54BF764C155A4FF36ABDFBFA0B7331C33E' -or
    -not (Test-Path $Candidate)) { throw 'Baseline hash mismatch or candidate missing' }
if ((& $Baseline --version) -notmatch '0\.7\.44' -or (& $Candidate --version) -notmatch '0\.7\.44') { throw 'Executable version mismatch' }
if (-not (Test-Path $Logs) -or -not (Test-Path $Beacon) -or
    -not (Test-Path (Join-Path $Template 'forest.json')) -or
    -not (Test-Path (Join-Path $Template 'field-results\generator.json'))) { throw 'Certified inputs missing' }
if ((Get-Content -Raw $Beacon | ConvertFrom-Json).round -ne 34829812) { throw 'Beacon round mismatch' }
$Results = @()
foreach ($Item in @(@{Name='baseline'; Binary=$Baseline},@{Name='candidate'; Binary=$Candidate})) {
  if (@(Get-CimInstance Win32_Process -Filter "Name = 'ecdlp.exe'" | Where-Object { $_.CommandLine -like '*--curve ss-128*' }).Count -ne 0) { throw 'Another SS-128 solver is active' }
  $Run = Join-Path $Dir $Item.Name
  if (Test-Path $Run) { throw "Output already exists: $Run" }
  $Forest = Join-Path $Run 'forest'
  $Cache = Join-Path $Forest 'field-results'
  New-Item -ItemType Directory -Path $Cache -Force | Out-Null
  Copy-Item -LiteralPath (Join-Path $Template 'forest.json') -Destination (Join-Path $Forest 'forest.json')
  Copy-Item -LiteralPath (Join-Path $Template 'field-results\generator.json') -Destination (Join-Path $Cache 'generator.json')
  if (@(Get-ChildItem $Cache -File).Count -ne 1) { throw 'Fresh cache contains a target answer' }
  $Proof = Join-Path $Run 'proof.json'
  $Out = Join-Path $Run 'stdout.log'
  $Err = Join-Path $Run 'stderr.log'
  $Arguments = @('solve','--curve','ss-128','--handle','jgajek','--date','2026-12-15','--beacon',$Beacon,'--field-logs',$Logs,'--sieve-descent',$Forest,'--preload-field-logs','--preload-seconds','900','--beacon-wait-seconds','1800','--threads','16','--max-seconds','3600','--sieve-trials','10000000','--out',$Proof)
  $Clock = [Diagnostics.Stopwatch]::StartNew()
  $Process = Start-Process -FilePath $Item.Binary -ArgumentList $Arguments -WorkingDirectory $Run -RedirectStandardOutput $Out -RedirectStandardError $Err -WindowStyle Hidden -PassThru -Wait
  $Clock.Stop()
  if ($Process.ExitCode -ne 0 -or -not (Test-Path $Proof)) { throw "$($Item.Name) solve failed: exit $($Process.ExitCode)" }
  & $Candidate verify $Proof *> $null
  if ($LASTEXITCODE -ne 0) { throw "$($Item.Name) proof failed native verification" }
  $Line = Get-Content $Err | Where-Object { $_.StartsWith('Curve-log search: ') } | Select-Object -Last 1
  if (-not $Line) { throw "$($Item.Name) telemetry missing" }
  $Telemetry = $Line.Substring('Curve-log search: '.Length) | ConvertFrom-Json
  $ProofData = Get-Content -Raw $Proof | ConvertFrom-Json
  if ($ProofData.curve_id -ne 'ss-128' -or $ProofData.beacon.round -ne 34829812 -or
      $Telemetry.trials[0] -ne 0 -or $Telemetry.trials[1] -le 0) { throw "$($Item.Name) proof identity mismatch or cached answer" }
  $Results += [pscustomobject]@{name=$Item.Name; wall_ms=$Clock.ElapsedMilliseconds; compute_ms=$ProofData.compute_ms; trials=$Telemetry.trials; binary_sha256=(Get-FileHash $Item.Binary -Algorithm SHA256).Hash; proof_sha256=(Get-FileHash $Proof -Algorithm SHA256).Hash; proof=$Proof}
  $Results | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $Dir 'results.json') -Encoding UTF8
}
