param(
    [ValidateSet('v1', 'v2')][string]$Mode,
    [long]$StartRound,
    [int]$Count = 10,
    [string]$Output
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Hash = '52db9ba70e0cc0f6eaf7803dd07447a1f5477735fd3f661792ba94600c84e971'
$Genesis = 1692803367L
$Period = 3L
Add-Type -AssemblyName System.Net.Http
$handler = New-Object System.Net.Http.HttpClientHandler
$client = New-Object System.Net.Http.HttpClient($handler)
$client.Timeout = [TimeSpan]::FromMilliseconds(650)
$client.DefaultRequestHeaders.UserAgent.ParseAdd('ecdlp-relay-probe/1')
$rows = @()
try {
    $warm = "https://api.drand.sh/$Hash/public/34916212"
    if ($Mode -eq 'v2') { $warm = "https://api.drand.sh/v2/chains/$Hash/rounds/34916212" }
    try { $response = $client.GetAsync($warm).GetAwaiter().GetResult(); $response.Dispose() } catch {}
    for ($round = $StartRound; $round -lt $StartRound + $Count; $round++) {
        $anchor = [DateTimeOffset]::FromUnixTimeSeconds($Genesis + ($round - 1) * $Period)
        $url = "https://api.drand.sh/$Hash/public/$round"
        if ($Mode -eq 'v2') { $url = "https://api.drand.sh/v2/chains/$Hash/rounds/$round" }
        while ([DateTimeOffset]::UtcNow -lt $anchor.AddMilliseconds(-100)) {
            Start-Sleep -Milliseconds 10
        }
        $attempts = 0
        $found = $false
        while ([DateTimeOffset]::UtcNow -lt $anchor.AddSeconds(2)) {
            $attempts++
            try {
                $response = $client.GetAsync($url).GetAwaiter().GetResult()
                try {
                    $body = $response.Content.ReadAsStringAsync().GetAwaiter().GetResult()
                    $at = [DateTimeOffset]::UtcNow
                    if ($response.IsSuccessStatusCode) {
                        $beacon = $body | ConvertFrom-Json
                        if ([long]$beacon.round -eq $round -and $beacon.signature -match '^[0-9a-f]{96}$') {
                            $rows += [pscustomobject]@{
                                mode = $Mode; round = $round
                                delay_ms = [Math]::Round(($at - $anchor).TotalMilliseconds, 3)
                                attempts = $attempts; signature = $beacon.signature
                            }
                            $found = $true
                            break
                        }
                    }
                } finally { $response.Dispose() }
            } catch {}
            Start-Sleep -Milliseconds 50
        }
        if (-not $found) {
            $rows += [pscustomobject]@{mode=$Mode;round=$round;delay_ms=$null;attempts=$attempts;signature=$null}
        }
    }
} finally {
    $client.Dispose()
    $handler.Dispose()
    $rows | ConvertTo-Json -Depth 3 | Set-Content -Encoding UTF8 -LiteralPath $Output
}
