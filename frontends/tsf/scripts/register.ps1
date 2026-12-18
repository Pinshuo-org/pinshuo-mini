# Registers or unregisters the TSF text service (requires Administrator). In-place registration: the COM class points at pinshuo_mini_tsf.dll in -Dir, so the artifact directory must not be moved or deleted afterwards.
#   .\register.ps1 -Dir .\dist\x86_64              register
#   .\register.ps1 -Dir .\dist\x86_64 -Unregister  unregister (and stop the proxy process)
# Registration only makes the system recognize the input method "拼说mini"; it does not make it the current one. Add it under Settings > 时间和语言 > 语言和区域 > 中文 > 键盘 (the zh-CN Settings labels),
# or activate it for a single process as desktop-test.ps1 does.
# Not run on real Windows yet.
param(
    [Parameter(Mandatory = $true)][string]$Dir,
    [switch]$Unregister
)
$ErrorActionPreference = 'Stop'
$principal = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw "run as Administrator" }
$dll = Join-Path (Resolve-Path $Dir) "pinshuo_mini_tsf.dll"
if (-not (Test-Path $dll)) { throw "$dll not found" }
if ($Unregister) {
    # regsvr32 is a GUI program: called directly, PowerShell does not wait for it and $LASTEXITCODE is empty, so Start-Process -Wait is used to get the exit code.
    $p = Start-Process regsvr32.exe -ArgumentList '/s', '/u', "`"$dll`"" -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "regsvr32 /u failed ($($p.ExitCode))" }
    Get-Process pinshuo-mini-proxy -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$(Split-Path $dll)*" } | Stop-Process
    # Unregistering only clears HKLM. An "enabled" record under the user account (present if desktop-test or the user added the input method in Settings) would be left pointing at a deleted DLL.
    # The CLSID matches CLSID_PINSHUO in dll/src/com.rs.
    Remove-Item -Recurse -ErrorAction SilentlyContinue "HKCU:\Software\Microsoft\CTF\TIP\{ACA3475B-A4E4-400A-B75D-E3ED2ED36363}"
    Write-Host "unregistered $dll"
} else {
    $p = Start-Process regsvr32.exe -ArgumentList '/s', "`"$dll`"" -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "regsvr32 failed ($($p.ExitCode))" }
    Write-Host "registered $dll"
}
