# Desktop test: fake Gateway + real proxy + real DLL + real TSF. Must run in an interactive desktop session (session 0 over SSH cannot see the desktop):
#   On a remote machine, run it in the console session via a scheduled task, for example my_ansible's playbooks/win_interactive.yml.
# Run register.ps1 first to register the DLL. A window appears on the desktop for a few seconds and keys are sent; do not touch the keyboard meanwhile.
#   .\desktop-test.ps1 -Dir .\dist\x86_64 -Out C:\temp\pinshuo-mini-desktop
# Tests the candidate window drawn by the DLL itself (there is no UI helper process).
# Not run on real Windows yet.
param(
    [Parameter(Mandatory = $true)][string]$Dir,
    [Parameter(Mandatory = $true)][string]$Out
)
$ErrorActionPreference = 'Stop'
$Dir = (Resolve-Path $Dir).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$gwFile = Join-Path $Out "gateway.txt"
Remove-Item -ErrorAction SilentlyContinue $gwFile, (Join-Path $Out "result.txt"), (Join-Path $Out "shot.bmp")
$gw = Start-Process -FilePath (Join-Path $Dir "fake-gateway.exe") -ArgumentList $gwFile -PassThru -WindowStyle Hidden
try {
    for ($i = 0; $i -lt 50 -and -not (Test-Path $gwFile); $i++) { Start-Sleep -Milliseconds 100 }
    $addr = (Get-Content $gwFile -Raw).Trim()
    "gateway $addr" | Tee-Object (Join-Path $Out "result.txt")
    & (Join-Path $Dir "desktop-test.exe") $addr (Join-Path $Out "shot.bmp") 2>&1 | Tee-Object -Append (Join-Path $Out "result.txt")
    "exit $LASTEXITCODE" | Tee-Object -Append (Join-Path $Out "result.txt")
} finally {
    Stop-Process -Id $gw.Id -ErrorAction SilentlyContinue
    # The proxy started by the test (the DLL starts it from its own directory)
    Get-Process pinshuo-mini-proxy -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$Dir*" } | Stop-Process
}
