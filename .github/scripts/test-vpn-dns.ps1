# Connects a WireGuard VPN that leads nowhere and checks that choosing a DNS server in ZapBoost
# leaves the VPN's own alone. It installs WireGuard and changes DNS, so it refuses to run outside
# GitHub Actions.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if (-not $env:GITHUB_ACTIONS) {
    throw 'This installs WireGuard and changes DNS. Run it on GitHub Actions only.'
}

$vpn = 'zapboost-test'
$wireguard = "$env:ProgramFiles\WireGuard\wireguard.exe"

function New-Key {
    $bytes = New-Object byte[] 32
    [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
    [Convert]::ToBase64String($bytes)
}

try {
    $setup = "$env:RUNNER_TEMP\wireguard.msi"
    Invoke-WebRequest -UseBasicParsing -OutFile $setup `
        'https://download.wireguard.com/windows-client/wireguard-amd64-1.1.1.msi'
    if ((Get-FileHash $setup).Hash -ne '7bfed60ad61b785c914b38b61555a975488e1d3ec472dbfb2fcdf498fca75242') {
        throw 'The WireGuard installer is not the expected file'
    }
    $install = Start-Process msiexec.exe "/i `"$setup`" /qn DO_NOT_LAUNCH=1" -Wait -PassThru
    if ($install.ExitCode -ne 0) { throw "WireGuard did not install, code $($install.ExitCode)" }

    # Only the address ZapBoost looks at goes through the VPN, so the runner stays online.
    $config = "$env:RUNNER_TEMP\$vpn.conf"
    Set-Content $config -Encoding Ascii @"
[Interface]
PrivateKey = $(New-Key)
Address = 10.99.0.2/32
DNS = 10.99.0.1

[Peer]
PublicKey = $(New-Key)
AllowedIPs = 1.1.1.1/32
Endpoint = 192.0.2.1:51820
"@
    Start-Process $wireguard "/installtunnelservice `"$config`"" -Wait
    $end = (Get-Date).AddSeconds(60)
    while (-not (Get-DnsClientServerAddress -InterfaceAlias $vpn -AddressFamily IPv4 -ErrorAction SilentlyContinue).ServerAddresses) {
        if ((Get-Date) -gt $end) { throw 'The VPN did not connect' }
        Start-Sleep -Milliseconds 500
    }

    $env:ZAPBOOST_TEST_VPN = $vpn
    # Through cmd, because Windows PowerShell takes cargo's progress messages for errors.
    $output = cmd /c 'cargo test --locked --manifest-path src-tauri/Cargo.toml --test vpn_dns -- --ignored --nocapture 2>&1'
    $failed = $LASTEXITCODE -ne 0
    Start-Process $wireguard "/uninstalltunnelservice $vpn" -Wait
} catch {
    $output = "$_ (line $($_.InvocationInfo.ScriptLineNumber))"
    $failed = $true
}

$output
$summary = $output | Where-Object { $_ -notmatch '^\s*(Compiling|Checking|Finished|Running|$)' } | Select-Object -Last 20
# Unlike the log, this note can be read without signing in to GitHub.
"::$(if ($failed) { 'error' } else { 'notice' }) title=DNS next to a VPN::$($summary -join '%0A')"
exit [int]$failed
