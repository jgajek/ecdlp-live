param(
    [Parameter(Mandatory = $true)][ValidateSet('char3-97', 'char3-163')][string]$Curve,
    [ValidateRange(1, 256)][int]$Threads = 12
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$binary = Join-Path $root 'pkg\ecdlp-participant-v0.7.93-x86_64-pc-windows-msvc-cuda\ecdlp.exe'
$expectedBinary = '631BD73FFC4CEA8A4DD4E1AD58578AAA4F99596E97655111CE7F24A501838B08'
$table = Join-Path $root "$Curve.fb"
$stdout = Join-Path $root "$Curve.stdout.log"
$stderr = Join-Path $root "$Curve.stderr.log"
$result = Join-Path $root "$Curve.result.json"
$started = [datetime]::UtcNow
try {
    if ((Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash -ne $expectedBinary) {
        throw 'QPA candidate binary checksum mismatch'
    }
    foreach ($path in @($table, "$table.building", "$table.glog", $result)) {
        if (Test-Path -LiteralPath $path) { throw "existing QPA output: $path" }
    }
    $process = Start-Process -FilePath $binary `
        -ArgumentList @('char3-prepare', '--curve', $Curve, '--field-logs', $table,
            '--threads', "$Threads") -WindowStyle Hidden -Wait -PassThru `
        -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    if ($process.ExitCode -ne 0) {
        throw "QPA preparation exited $($process.ExitCode); inspect $stderr"
    }
    $expectedSize = if ($Curve -eq 'char3-97') { 1773492 } else { 3547252 }
    $size = (Get-Item -LiteralPath $table).Length
    if ($size -ne $expectedSize -or !(Test-Path -LiteralPath "$table.glog")) {
        throw 'QPA table size or generator-log cache is invalid'
    }
    $answer = [pscustomobject]@{
        schema = 'ecdlp-participant/char3-qpa-prepare-result/v1'
        status = 'complete'
        curve = $Curve
        threads = $Threads
        started_utc = $started.ToString('o')
        finished_utc = [datetime]::UtcNow.ToString('o')
        binary_sha256 = $expectedBinary.ToLowerInvariant()
        table_bytes = $size
        table_sha256 = (Get-FileHash -LiteralPath $table -Algorithm SHA256).Hash.ToLowerInvariant()
        glog_sha256 = (Get-FileHash -LiteralPath "$table.glog" -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    $answer | ConvertTo-Json -Compress | Set-Content -LiteralPath $result -Encoding UTF8
} catch {
    $answer = [pscustomobject]@{
        schema = 'ecdlp-participant/char3-qpa-prepare-result/v1'
        status = 'failed'
        curve = $Curve
        threads = $Threads
        started_utc = $started.ToString('o')
        finished_utc = [datetime]::UtcNow.ToString('o')
        error = "$_"
    }
    $answer | ConvertTo-Json -Compress | Set-Content -LiteralPath $result -Encoding UTF8
    throw
}
