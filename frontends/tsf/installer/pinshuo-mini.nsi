; Windows installer (NSIS): installs the TSF DLL and proxy process into Program Files, registers the text service, and adds an entry to "Apps and features".
; Do not call makensis directly; use scripts/build-installer.sh (it prepares the payload, passes the arguments and optionally signs).
; Not run on real Windows: the installer has only been built with makensis on Linux.
;
; Required defines: -DSRC=<payload dir> -DOUT=<output installer path> -DVERSION=<x.y.z> -DARCH=<x86_64|aarch64|i686>
; Optional define: -DSIGN=<signing script path>   if set, called once as "<SIGN> <file>" after the installer and the uninstaller are generated
;
; Command line (built into NSIS):
;   Setup.exe /S                    silent install, no dialogs, no restart required (the Microsoft Store EXE submission path requires silent install)
;   Setup.exe /S /D=C:\PinshuoMini      set the install directory (/D must be the last argument, without quotes)
;   uninstall.exe /S                silent uninstall
; Exit codes: 0 success; 1 user cancelled; 2 system is not 64-bit; 3 text service registration failed; 4 unsafe install directory.
;
; Registration calls DllRegisterServer in the DLL via regsvr32, the same as scripts/register.ps1: it registers only and does not enable (the user adds it in system settings).
; It cannot be an MSIX: processes outside the package cannot load the DLL inside it, and registration would not reach the real HKLM (decision 0024).

Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel admin
ManifestSupportedOS all
ManifestDPIAware true

!ifndef SRC
  !error "missing -DSRC"
!endif
!ifndef OUT
  !error "missing -DOUT"
!endif
!ifndef VERSION
  !error "missing -DVERSION"
!endif
!ifndef ARCH
  !define ARCH "x86_64"
!endif

!define NAME "Pinshuo Mini 拼说mini"
!define PUBLISHER "Pinshuo"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\PinshuoMini"
; Same as CLSID_PINSHUO in dll/src/com.rs.
!define CLSID "{ACA3475B-A4E4-400A-B75D-E3ED2ED36363}"
!define DLL "pinshuo_mini_tsf.dll"

!include "MUI2.nsh"
!include "x64.nsh"
!include "LogicLib.nsh"

; Version: VIProductVersion needs four numeric parts; VERSION may be x.y.z or have a suffix (0.1.0-rc1), and the suffix only goes into the displayed version.
!ifndef VERSION4
  !define VERSION4 "${VERSION}.0"
!endif

Name "${NAME}"
OutFile "${OUT}"
BrandingText "Pinshuo Mini ${VERSION}"
VIProductVersion "${VERSION4}"
VIAddVersionKey "ProductName" "Pinshuo Mini"
VIAddVersionKey "CompanyName" "${PUBLISHER}"
VIAddVersionKey "FileDescription" "Pinshuo Mini installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Apache-2.0"

; The 64-bit installer goes to Program Files, the 32-bit (i686) one to Program Files (x86); the registry and system directory follow the architecture.
!if "${ARCH}" == "i686"
  !define ROOT "$PROGRAMFILES"
  !define REGVIEW 32
!else
  !define ROOT "$PROGRAMFILES64"
  !define REGVIEW 64
!endif
InstallDir "${ROOT}\PinshuoMini"

!ifdef SIGN
  !finalize '"${SIGN}" "%1"'
  !uninstfinalize '"${SIGN}" "%1"'
!endif

!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

LangString MSG_NEED_64 ${LANG_SIMPCHINESE} "拼说mini 的这个安装包只能安装在 64 位 Windows 上。"
LangString MSG_NEED_64 ${LANG_ENGLISH} "This installer only supports 64-bit Windows."
LangString MSG_BAD_DIR ${LANG_SIMPCHINESE} "安装目录不安全(不能是盘符根目录或系统目录):$INSTDIR"
LangString MSG_BAD_DIR ${LANG_ENGLISH} "Unsafe install directory (not a drive root or a system directory): $INSTDIR"
LangString MSG_REG_FAIL ${LANG_SIMPCHINESE} "注册文本服务失败(regsvr32 退出码 $0)。文件已复制,输入法未注册。"
LangString MSG_REG_FAIL ${LANG_ENGLISH} "Registering the text service failed (regsvr32 exit code $0). Files were copied but the input method is not registered."
LangString MSG_REBOOT ${LANG_SIMPCHINESE} "部分旧文件正被应用占用,会在下次重启时删除。输入法不需要重启就能用;已打开的应用要重新打开才用上新版本。"
LangString MSG_REBOOT ${LANG_ENGLISH} "Some old files are in use and will be removed at the next restart. The input method works without a restart; already running apps need to be reopened to pick up the new version."

; The install directory must not be a drive root, Program Files itself or the Windows directory: uninstall deletes it recursively.
!macro CheckInstDir
  StrLen $R1 $INSTDIR
  ${If} $R1 <= 3
  ${OrIf} $INSTDIR == $PROGRAMFILES
  ${OrIf} $INSTDIR == $PROGRAMFILES64
  ${OrIf} $INSTDIR == $WINDIR
  ${OrIf} $INSTDIR == $SYSDIR
    MessageBox MB_OK|MB_ICONSTOP "$(MSG_BAD_DIR)" /SD IDOK
    SetErrorLevel 4
    Abort
  ${EndIf}
!macroend

Function .onInit
!if "${ARCH}" != "i686"
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "$(MSG_NEED_64)" /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}
!endif
  SetRegView ${REGVIEW}
  ; Upgrades reuse the previous install directory; if /D= is given on the command line it is left alone ($INSTDIR is no longer the default).
  ${If} $INSTDIR == "${ROOT}\PinshuoMini"
    ReadRegStr $R0 HKLM "${UNINST_KEY}" "InstallLocation"
    ${If} $R0 != ""
      StrCpy $INSTDIR $R0
    ${EndIf}
  ${EndIf}
FunctionEnd

; Stop our own processes (the proxy does not load the DLL but holds its own exe). Matches by image name only; other programs are not touched.
!macro StopOurProcesses
  nsExec::Exec '"$WINDIR\System32\taskkill.exe" /F /IM pinshuo-mini-proxy.exe'
  Pop $R9
!macroend

Section "PinshuoMini" SecMain
  SectionIn RO
  SetShellVarContext all
  SetRegView ${REGVIEW}
!if "${ARCH}" != "i686"
  ; In a 32-bit installer process System32 is redirected to SysWOW64, where regsvr32 is 32-bit and cannot register a 64-bit DLL.
  ${DisableX64FSRedirection}
!endif
  !insertmacro CheckInstDir
  !insertmacro StopOurProcesses

  SetOutPath "$INSTDIR"

  ; The DLL may be loaded by applications: it cannot be overwritten or deleted, but it can be renamed. Rename it out of the way, then write the new file; the old file is deleted at restart.
  ${If} ${FileExists} "$INSTDIR\${DLL}"
    ClearErrors
    Delete "$INSTDIR\${DLL}"
    ${If} ${Errors}
      ; Find an unused .oldN name (delete any leftover from last time that can now be deleted).
      StrCpy $R2 0
      ${Do}
        IntOp $R2 $R2 + 1
        ${IfNot} ${FileExists} "$INSTDIR\${DLL}.old$R2"
          ${ExitDo}
        ${EndIf}
        ClearErrors
        Delete "$INSTDIR\${DLL}.old$R2"
        ${IfNot} ${Errors}
          ${ExitDo}
        ${EndIf}
      ${Loop}
      ClearErrors
      Rename "$INSTDIR\${DLL}" "$INSTDIR\${DLL}.old$R2"
      ${If} ${Errors}
        ; Renaming failed too: leave it to be replaced at restart.
        Rename /REBOOTOK "$INSTDIR\${DLL}" "$INSTDIR\${DLL}.old$R2"
      ${EndIf}
      Delete /REBOOTOK "$INSTDIR\${DLL}.old$R2"
    ${EndIf}
  ${EndIf}
  File "${SRC}\${DLL}"

  ; The remaining files (proxy, LICENSE, NOTICE).
  File /r /x "${DLL}" "${SRC}\*.*"

  ; Register the text service. Registering again is idempotent.
  ExecWait '"$WINDIR\System32\regsvr32.exe" /s "$INSTDIR\${DLL}"' $0
  ${If} $0 != 0
    MessageBox MB_OK|MB_ICONSTOP "$(MSG_REG_FAIL)" /SD IDOK
    SetErrorLevel 3
    Abort
  ${EndIf}

  WriteUninstaller "$INSTDIR\uninstall.exe"
  SectionGetSize ${SecMain} $1
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayName" "${NAME}"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINST_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKLM "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\pinshuo-mini-proxy.exe"
  WriteRegStr HKLM "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKLM "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKLM "${UNINST_KEY}" "EstimatedSize" $1
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoRepair" 1

  ; Some old files can only be deleted after a restart (the DLL is held by an application). Do not force a restart; just inform the user.
  ${If} ${RebootFlag}
    MessageBox MB_OK|MB_ICONINFORMATION "$(MSG_REBOOT)" /SD IDOK
  ${EndIf}
!if "${ARCH}" != "i686"
  ${EnableX64FSRedirection}
!endif
SectionEnd

Function un.onInit
  SetRegView ${REGVIEW}
FunctionEnd

Section "Uninstall"
  SetShellVarContext all
  SetRegView ${REGVIEW}
!if "${ARCH}" != "i686"
  ${DisableX64FSRedirection}
!endif
  !insertmacro CheckInstDir
  !insertmacro StopOurProcesses

  ; Unregister: delete the COM class and CTF\TIP under HKLM. If the DLL cannot be loaded (deleted or corrupted), regsvr32 fails, so the keys are deleted directly below as a fallback.
  ExecWait '"$WINDIR\System32\regsvr32.exe" /s /u "$INSTDIR\${DLL}"' $0
  DeleteRegKey HKLM "Software\Microsoft\CTF\TIP\${CLSID}"
  DeleteRegKey HKLM "Software\Classes\CLSID\${CLSID}"
  ; The current user's "enabled" record: left in place it would point at a deleted DLL (other users' records are ignored by the system when loading fails).
  DeleteRegKey HKCU "Software\Microsoft\CTF\TIP\${CLSID}"

  ; The DLL may still be held by an application: RMDir /REBOOTOK deletes whatever could not be removed at restart.
  RMDir /r /REBOOTOK "$INSTDIR"
  DeleteRegKey HKLM "${UNINST_KEY}"
!if "${ARCH}" != "i686"
  ${EnableX64FSRedirection}
!endif
SectionEnd
