[CmdletBinding()]
param([switch]$PlanOnly, [switch]$Install)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if ($PlanOnly -and $Install) { throw 'Choose PlanOnly or Install' }
$root = 'C:\Users\jgaje\ecdlp-live-runtime\experiments\cpu80-unbalanced-2026-12-20'
$candidate = Join-Path $root 'ecdlp-candidate.exe'
$control = Join-Path $root 'ecdlp-control.exe'
$candidateHash = '91AB82498D9C403519688E16F8157A83FCA984BBC59FB6F3371D62FAECEDB5FB'
$controlHash = '9CF9278DFB19D829A06E05EA3149C910E1A12A267E53B2CFEBC278B7A9EA180D'
$beacon = 'C:\Users\jgaje\ecdlp-live-runtime\daily\state\jgajek\2026-12-17\beacon.json'
$beaconHash = '26038B741FC9E289AE2A406B99DC08282F7EA1D98AB284B02B4A83726289C080'
$collector = 'C:\Users\jgaje\ecdlp-live-runtime\daily\benchmark-workstation-cpu.ps1'
$candidateRun = Join-Path $root 'run'
$controlRun = Join-Path $root 'control-run'
$log = Join-Path $root 'control-watcher.log'
$candidateTask = 'ecdlp-live-cpu80-unbalanced-2026-12-20'
$watcherTask = 'ecdlp-live-cpu80-control-after-candidate-2026-12-20'
$deadlineUtc = [datetime]::SpecifyKind([datetime]'2026-12-20 13:20:00', [DateTimeKind]::Utc)
function Write-Log([string]$message) {
    $line = [datetime]::UtcNow.ToString('o') + ' ' + $message
    Add-Content -LiteralPath $log -Value $line
    Write-Output $line
}
foreach ($pair in @(@($candidate, $candidateHash), @($control, $controlHash), @($beacon, $beaconHash))) {
    if (-not (Test-Path -LiteralPath $pair[0])) { throw "Missing $($pair[0])" }
    if ((Get-FileHash -LiteralPath $pair[0] -Algorithm SHA256).Hash -ne $pair[1]) {
        throw "SHA256 mismatch: $($pair[0])"
    }
}
if (-not (Test-Path -LiteralPath $collector)) { throw 'Missing benchmark collector' }
if ($PlanOnly) {
    [pscustomobject]@{
        candidate_task = [string](Get-ScheduledTask -TaskName $candidateTask).State
        control_binary_sha256 = $controlHash
        beacon_sha256 = $beaconHash
        control_output = $controlRun
        candidate_deadline_utc = $deadlineUtc.ToString('o')
    } | ConvertTo-Json -Compress
    return
}
if ($Install) {
    if ([datetime]::UtcNow -ge $deadlineUtc) { throw 'Candidate deadline has passed' }
    if (Get-ScheduledTask -TaskName $watcherTask -ErrorAction SilentlyContinue) {
        throw 'Control watcher task already exists'
    }
    if (Test-Path -LiteralPath $controlRun) { throw 'Control output directory already exists' }
    $action = New-ScheduledTaskAction -Execute (Join-Path $PSHOME 'powershell.exe') `
        -Argument ('-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File "' + $PSCommandPath + '"') `
        -WorkingDirectory $root
    $trigger = New-ScheduledTaskTrigger -Once -At ((Get-Date).AddSeconds(45))
    $principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
    $settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit (New-TimeSpan -Hours 8) -StartWhenAvailable:$false
    Register-ScheduledTask -TaskName $watcherTask -Action $action -Trigger $trigger `
        -Principal $principal -Settings $settings `
        -Description 'Sequential signed ECDLP-80 control solve after verified CPU candidate; no submission' | Out-Null
    Write-Log "Registered $watcherTask"
    return
}
while ([datetime]::UtcNow -lt $deadlineUtc) {
    $task = Get-ScheduledTask -TaskName $candidateTask
    $process = @(Get-CimInstance Win32_Process -Filter "name = 'ecdlp-candidate.exe'")
    if ($task.State -eq 'Running' -or $process.Count -gt 0) {
        Start-Sleep -Seconds 30
        continue
    }
    $resultPath = Join-Path $candidateRun 'results.json'
    $proofPath = Join-Path $candidateRun 'proof.json'
    if (-not (Test-Path -LiteralPath $resultPath) -or -not (Test-Path -LiteralPath $proofPath)) {
        throw 'Candidate task ended without both collector report and proof'
    }
    $result = Get-Content -LiteralPath $resultPath -Raw | ConvertFrom-Json
    if ($result.status -ne 'verified-native' -or $result.binary_sha256 -ne $candidateHash.ToLowerInvariant() -or
        $result.beacon_sha256 -ne $beaconHash.ToLowerInvariant() -or $result.curve -ne 'ecdlp-80' -or
        $result.handle -ne 'jgajek') { throw 'Candidate result is not the expected verified signed solve' }
    & $control verify $proofPath *> $null
    if ($LASTEXITCODE -ne 0) { throw 'Released verifier rejected candidate proof' }
    if (Test-Path -LiteralPath $controlRun) { throw 'Control output directory already exists' }
    Write-Log 'Candidate proof verified; starting fresh same-target released control'
    & $collector -Binary $control -Beacon $beacon -Date 2026-12-17 -Curve ecdlp-80 `
        -OutputDirectory $controlRun -Backend word-seeded-negation -Threads 24 -Seconds 10800 `
        -Handle jgajek | Out-File -LiteralPath $log -Append -Encoding utf8
    $controlResult = Get-Content -LiteralPath (Join-Path $controlRun 'results.json') -Raw | ConvertFrom-Json
    if ($controlResult.status -ne 'verified-native' -or
        $controlResult.binary_sha256 -ne $controlHash.ToLowerInvariant()) {
        throw 'Released control did not produce the expected verified signed proof'
    }
    Write-Log 'Released same-target control completed and verified'
    exit 0
}
Write-Log 'Candidate did not finish before deadline; control not started'
exit 1
