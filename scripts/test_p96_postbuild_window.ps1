# Exercise the actual postbuild date selector without starting a GPU job.
$ErrorActionPreference = 'Stop'
$source = Join-Path $PSScriptRoot 'workstation-p96-postbuild.ps1'
$tokens = $null
$errors = $null
$ast = [System.Management.Automation.Language.Parser]::ParseFile(
    $source, [ref]$tokens, [ref]$errors)
if ($errors) { throw ($errors | Out-String) }
$function = $ast.Find({
    param($node)
    $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and
    $node.Name -eq 'Get-DailyWindow'
}, $true)
if (-not $function) { throw 'Postbuild daily-window function is missing' }
. ([scriptblock]::Create($function.Extent.Text))

function WindowAt([string]$timestamp) {
    $now = ([datetimeoffset]::Parse($timestamp)).UtcDateTime
    Get-DailyWindow $now
}
$beforeCutoff = WindowAt '2026-12-26T23:30:00Z'
$afterCutoff = WindowAt '2026-12-26T23:36:00Z'
$nextRound = WindowAt '2026-12-27T00:00:00Z'
if ($beforeCutoff.date -ne '2026-12-26' -or
    $beforeCutoff.search_seconds -ne 420 -or
    -not $beforeCutoff.eligible) { throw 'A usable current round was rejected' }
if ($afterCutoff.date -ne '2026-12-26' -or
    $afterCutoff.search_seconds -ne 60 -or
    $afterCutoff.eligible) { throw 'A too-short current round was accepted' }
if ($nextRound.date -ne '2026-12-27' -or
    $nextRound.search_seconds -ne 85020 -or
    -not $nextRound.eligible) { throw 'UTC rollover did not select the new round' }
'P96 postbuild UTC rollover window passed'
