Unicode true
!include "MUI2.nsh"
!include "WinVer.nsh"
!include "FileFunc.nsh"
!include "sassy-media-shell.nsh"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\SassyPlayer"
!define CAPABILITIES "Software\SassyPlayer\Capabilities"
!define FILE_CHOICES "Software\SassyPlayer\Files"
!define MEDIA_CLASS "SassyPlayer.Media"
!define REGISTERED_APP_NAME "Sassy Player"

Name "Sassy Player"
OutFile "${INSTALLER}"
InstallDir "$LOCALAPPDATA\Programs\SassyPlayer"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
RequestExecutionLevel user
# Allow extraction to seek past a skipped libmpv without decompressing it.
SetCompressor lzma
# 32 MiB recovers most of the compression gain without a 64 MiB decoder buffer.
SetCompressorDictSize 32
VIProductVersion "${PRODUCT_VERSION}.0"
VIAddVersionKey /LANG=1033 "ProductName" "Sassy Player"
VIAddVersionKey /LANG=1033 "ProductVersion" "${PRODUCT_VERSION}"
VIAddVersionKey /LANG=1033 "FileVersion" "${PRODUCT_VERSION}"
VIAddVersionKey /LANG=1033 "FileDescription" "Sassy Player setup"
VIAddVersionKey /LANG=1033 "LegalCopyright" "Copyright (c) 2026 Jagesh Pandey. GPL-3.0-only. Credits are in NOTICE"

Var IsUpdate
Var SetupMutex
Var ReuseMpv
# The player has closed by itself, so its other windows must stay open.
Var OnClose
# Every type looks the same when its own icon was not wanted.
Var PlainIcons

!define MUI_ICON "${APP_ICON}"
!define MUI_UNICON "${APP_ICON}"
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipRegularInstallWelcome
!define MUI_WELCOMEPAGE_TITLE "$(SassyPlayerUpdateTitle)"
!define MUI_WELCOMEPAGE_TEXT "$(SassyPlayerUpdateText)"
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipUpdateOptions
!insertmacro MUI_PAGE_COMPONENTS
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipUpdateOptions
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\sassy-player.exe"
!define MUI_FINISHPAGE_RUN_TEXT "$(SassyPlayerFinishLaunch)"
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "$(SassyPlayerFinishDefault)"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION OpenDefaultPlayerSettings
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

LangString SassyPlayerFinishLaunch ${LANG_ENGLISH} "Launch Sassy Player now"
LangString SassyPlayerFinishDefault ${LANG_ENGLISH} "Choose default apps in Windows Settings"
LangString SassyPlayerComponent ${LANG_ENGLISH} "Sassy Player with the built-in media browser."
LangString SassyPlayerDesktop ${LANG_ENGLISH} "Desktop shortcut"
LangString SassyPlayerDesktopDescription ${LANG_ENGLISH} "Put Sassy Player on the desktop."
LangString SassyPlayerIcons ${LANG_ENGLISH} "Icons for video and music files"
LangString SassyPlayerIconsDescription ${LANG_ENGLISH} "Files that open with Sassy Player show an icon with their type."
LangString SassyPlayerThumbnails ${LANG_ENGLISH} "File Explorer thumbnails"
LangString SassyPlayerThumbnailsMissing ${LANG_ENGLISH} "File Explorer thumbnails (requires Media Feature Pack)"
LangString SassyPlayerThumbnailsDescription ${LANG_ENGLISH} "Pick a clearer frame for MP4, M4V, MOV, MKV and WebM using Windows codecs. Keeps third-party providers and default apps."
LangString SassyPlayerUpdateTitle ${LANG_ENGLISH} "Update Sassy Player"
LangString SassyPlayerUpdateText ${LANG_ENGLISH} "Continue to install Sassy Player ${PRODUCT_VERSION}. Setup will close the running player and keep your settings, playback history and favorites."
LangString SassyPlayerUpdateNotInstalled ${LANG_ENGLISH} "Setup could not find the existing Sassy Player installation."
LangString SassyPlayerSetupRunning ${LANG_ENGLISH} "Close the other Sassy Player Setup window and try again."

!ifdef LITE_UPDATE
LangString SassyPlayerLiteOnly ${LANG_ENGLISH} "This file is for in-app updates. Download the full Sassy Player setup for a manual installation."
!else
LangString SassyPlayerMpvError ${LANG_ENGLISH} "Could not unpack or verify libmpv. Check available space and run setup again."
!endif
!include /CHARSET=UTF8 "sassy-process.nsh"
!include "sassy-hash.nsh"
!include "sassy-mpv.nsh"
!include /CHARSET=UTF8 "sassy-mcp.nsh"
!include /CHARSET=UTF8 "sassy-thumbnails.nsh"
!include /CHARSET=UTF8 "sassy-plugin-shell.nsh"
!insertmacro SassyPlayerProcessFunctions "" 0x40000000
!insertmacro SassyPlayerProcessFunctions "un." 0x40010000

!macro BeginSassyPlayerSetup
  # Retain the mutex until this process exits so two setup windows cannot replace the same files.
  System::Call 'kernel32::SetLastError(i 0)'
  System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\SassyPlayerSetup")p.r0 ?e'
  Pop $1
  StrCpy $SetupMutex $0
  ${If} $SetupMutex == 0
  ${OrIf} $1 == 183
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(SassyPlayerSetupRunning)" /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}
!macroend

Function .onInit
  !insertmacro BeginSassyPlayerSetup
  SetShellVarContext current
  SetRegView 64
  Call SelectInstalledComponents
  Call SelectShortcutAndIcons
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/ONCLOSE" $1
  ${IfNot} ${Errors}
    StrCpy $OnClose 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  ${IfNot} ${Errors}
    StrCpy $IsUpdate 1
    ReadRegStr $INSTDIR HKCU "${UNINSTALL_KEY}" "InstallLocation"
    ${If} $INSTDIR != ""
      IfFileExists "$INSTDIR\sassy-player.exe" update_target_found
    ${EndIf}
    MessageBox MB_OK|MB_ICONSTOP "$(SassyPlayerUpdateNotInstalled)" /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}
update_target_found:
!ifdef LITE_UPDATE
  # Reject standalone execution and runtime drift before asking the player to exit.
  ${If} $IsUpdate != 1
    MessageBox MB_OK|MB_ICONSTOP "$(SassyPlayerLiteOnly)" /SD IDOK
    SetErrorLevel 23
    Abort
  ${EndIf}
  Call CheckBundledMpv
  ${If} $ReuseMpv != 1
    SetErrorLevel 23
    Abort
  ${EndIf}
!endif
  ${If} $IsUpdate == 1
    Call AskForProtectedFolder
  ${EndIf}
FunctionEnd

# Version 3.10.2 starts an update without administrator rights, also in Program
# Files. Ask Windows here, before the running player is asked to close.
Function AskForProtectedFolder
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/ELEVATED" $1
  ${IfNot} ${Errors}
    Return
  ${EndIf}
  ClearErrors
  GetTempFileName $1 "$INSTDIR"
  ${IfNot} ${Errors}
    Delete "$1"
    Return
  ${EndIf}
  # Nobody is there to answer after the player closed.
  ${If} $OnClose == 1
    SetErrorLevel 2
    Abort
  ${EndIf}
  # The setup with more rights needs the lock.
  System::Call 'kernel32::CloseHandle(p $SetupMutex)'
  StrCpy $4 2
  # SHELLEXECUTEINFOW with SEE_MASK_NOCLOSEPROCESS.
  System::Call '*(&l4, i 0x40, p 0, w "runas", w "$EXEPATH", w "$0 /ELEVATED", w "$EXEDIR", i 1, p 0, p 0, p 0, p 0, i 0, p 0, p 0)p.r1'
  System::Call 'shell32::ShellExecuteExW(p r1)i.r2'
  ${If} $2 != 0
    System::Call '*$1(i, i, p, p, p, p, p, i, p, p, p, p, i, p, p.r3)'
    ${If} $3 != 0
      System::Call 'kernel32::WaitForSingleObject(p r3, i -1)'
      System::Call 'kernel32::GetExitCodeProcess(p r3, *i .r4)'
      System::Call 'kernel32::CloseHandle(p r3)'
    ${EndIf}
  ${EndIf}
  System::Free $1
  SetErrorLevel $4
  Quit
FunctionEnd

# Relaunch only after a successful, explicitly requested in-app update.
Function .onInstSuccess
  ${If} $IsUpdate == 1
  ${AndIf} ${Silent}
    ${GetParameters} $0
    ClearErrors
    ${GetOptions} $0 "/RELAUNCH" $1
    ${IfNot} ${Errors}
      SetOutPath "$INSTDIR"
      ClearErrors
      ${GetOptions} $0 "/ELEVATED" $1
      ${If} ${Errors}
        Exec '"$INSTDIR\sassy-player.exe"'
      ${Else}
        # Explorer starts the player without this setup's administrator rights.
        Exec '"$WINDIR\explorer.exe" "$INSTDIR\sassy-player.exe"'
      ${EndIf}
    ${EndIf}
  ${EndIf}
FunctionEnd

Function un.onInit
  !insertmacro BeginSassyPlayerSetup
FunctionEnd

Function SkipRegularInstallWelcome
  ${If} $IsUpdate != 1
    Abort
  ${EndIf}
FunctionEnd

Function SkipUpdateOptions
  ${If} $IsUpdate == 1
    Abort
  ${EndIf}
FunctionEnd

Function OpenDefaultPlayerSettings
  ${If} ${AtLeastBuild} 22000
    ClearErrors
    ExecShell "open" "ms-settings:defaultapps?registeredAppUser=${REGISTERED_APP_NAME}"
    ${IfNot} ${Errors}
      Return
    ${EndIf}
  ${EndIf}
  ExecShell "open" "ms-settings:defaultapps"
FunctionEnd

# Every type gets a file class of its own, so Explorer can show its own icon.
!macro RegisterMediaExtension EXT ID NAME ICON
  WriteRegStr HKCU "Software\Classes\${MEDIA_CLASS}.${ID}" "" "${NAME} media file"
  ${If} $PlainIcons == 1
    WriteRegStr HKCU "Software\Classes\${MEDIA_CLASS}.${ID}\DefaultIcon" "" "$INSTDIR\sassy-player.exe,0"
  ${Else}
    WriteRegStr HKCU "Software\Classes\${MEDIA_CLASS}.${ID}\DefaultIcon" "" "$INSTDIR\sassy-player.exe,-${ICON}"
  ${EndIf}
  WriteRegStr HKCU "Software\Classes\${MEDIA_CLASS}.${ID}\shell" "" "open"
  WriteRegStr HKCU "Software\Classes\${MEDIA_CLASS}.${ID}\shell\open" "" "Open with Sassy Player"
  WriteRegStr HKCU "Software\Classes\${MEDIA_CLASS}.${ID}\shell\open\command" "" '"$INSTDIR\sassy-player.exe" "%1"'
  WriteRegStr HKCU "${CAPABILITIES}\FileAssociations" ".${EXT}" "${MEDIA_CLASS}.${ID}"
  WriteRegStr HKCU "Software\Classes\.${EXT}\OpenWithProgids" "${MEDIA_CLASS}.${ID}" ""
  DeleteRegValue HKCU "Software\Classes\.${EXT}\OpenWithProgids" "${MEDIA_CLASS}"
  StrCpy $0 "Software\Classes\SystemFileAssociations\.${EXT}\shell\SassyPlayer.Play"
  Call UpdatePlayVerb
!macroend
!macro UnregisterMediaExtension EXT ID NAME ICON
  DeleteRegKey HKCU "Software\Classes\${MEDIA_CLASS}.${ID}"
  DeleteRegValue HKCU "Software\Classes\.${EXT}\OpenWithProgids" "${MEDIA_CLASS}.${ID}"
  DeleteRegValue HKCU "Software\Classes\.${EXT}\OpenWithProgids" "${MEDIA_CLASS}"
  DeleteRegKey /ifempty HKCU "Software\Classes\.${EXT}\OpenWithProgids"
  StrCpy $0 "Software\Classes\SystemFileAssociations\.${EXT}\shell\SassyPlayer.Play"
  Call un.RemovePlayVerb
!macroend
!include "${MEDIA_ASSOCIATIONS}"

# Only maintain an existing, opted-in command whose owner marker still
# matches the command line. A separate or modified verb is left alone.
Function UpdatePlayVerb
  ReadRegStr $1 HKCU "$0" "SassyPlayerPath"
  ${If} $1 != ""
    ReadRegStr $2 HKCU "$0\command" ""
    ${If} $2 == '"$1" "%1"'
    ${AndIf} $1 != "$INSTDIR\sassy-player.exe"
      WriteRegStr HKCU "$0\command" "" '"$INSTDIR\sassy-player.exe" "%1"'
      WriteRegStr HKCU "$0" "Icon" '"$INSTDIR\sassy-player.exe",0'
      WriteRegStr HKCU "$0" "SassyPlayerPath" "$INSTDIR\sassy-player.exe"
    ${EndIf}
  ${EndIf}
  ClearErrors
FunctionEnd

Function un.RemovePlayVerb
  ReadRegStr $1 HKCU "$0" "SassyPlayerPath"
  ${If} $1 == "$INSTDIR\sassy-player.exe"
    ReadRegStr $2 HKCU "$0\command" ""
    ${If} $2 == '"$1" "%1"'
      DeleteRegKey HKCU "$0"
    ${EndIf}
  ${EndIf}
  ClearErrors
FunctionEnd

Section "Sassy Player" SEC_PLAYER
  SectionIn RO
  SetShellVarContext current
  SetRegView 64
  Call EnsureSassyPlayerStopped
  Call KeepIconChoice
  Call InstallBundledMpv
  SetOutPath "$INSTDIR"
  Call InstallSassyPlayerMcp
  File /oname=sassy-player.exe "${PLAYER_EXE}"
  SetOutPath "$INSTDIR\licenses"
!ifndef LITE_UPDATE
  File /oname=zstd-LICENSE.txt "${ZSTD_LICENSE}"
!endif
  File /oname=SassyPlayer-LICENSE.txt "${PLAYER_LICENSE}"
  File /oname=SassyPlayer-NOTICE.txt "${PLAYER_NOTICE}"
  File /oname=libmpv-LGPL-3.0.txt "${MPV_LGPL3}"
  File /oname=libmpv-LICENSE.LGPL "${MPV_LICENSE}"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  SetOverwrite off
  File /oname=sassy-shortcut.ico "${APP_ICON}"
  SetOverwrite on
  CreateShortcut "$SMPROGRAMS\Sassy Player.lnk" "$INSTDIR\sassy-player.exe" "" "$INSTDIR\sassy-shortcut.ico" 0
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "Sassy Player"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${PRODUCT_VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\sassy-player.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  WriteRegStr HKCU "Software\Classes\${MEDIA_CLASS}" "" "Sassy Player media file"
  WriteRegStr HKCU "Software\Classes\${MEDIA_CLASS}\DefaultIcon" "" "$INSTDIR\sassy-player.exe,0"
  WriteRegStr HKCU "Software\Classes\${MEDIA_CLASS}\shell" "" "open"
  WriteRegStr HKCU "Software\Classes\${MEDIA_CLASS}\shell\open" "" "Open with Sassy Player"
  WriteRegStr HKCU "Software\Classes\${MEDIA_CLASS}\shell\open\command" "" '"$INSTDIR\sassy-player.exe" "%1"'
  WriteRegStr HKCU "${CAPABILITIES}" "ApplicationName" "${REGISTERED_APP_NAME}"
  WriteRegStr HKCU "${CAPABILITIES}" "ApplicationDescription" "Sassy Player Media Player"
  WriteRegStr HKCU "${CAPABILITIES}" "ApplicationIcon" "$INSTDIR\sassy-player.exe,0"
  WriteRegStr HKCU "Software\RegisteredApplications" "${REGISTERED_APP_NAME}" "${CAPABILITIES}"
  !insertmacro RegisterMediaExtensions
  Call InstallPluginPackage
SectionEnd

Section "$(SassyPlayerDesktop)" SEC_DESKTOP
  # An update never brings back a shortcut that was deleted.
  ${If} $IsUpdate != 1
    CreateShortcut "$DESKTOP\Sassy Player.lnk" "$INSTDIR\sassy-player.exe" "" "$INSTDIR\sassy-shortcut.ico" 0
  ${EndIf}
SectionEnd

Section "$(SassyPlayerIcons)" SEC_ICONS
SectionEnd

Section /o "$(SassyPlayerThumbnails)" SEC_THUMBNAILS
  Call InstallThumbnailProvider
SectionEnd

Section -ShellMetadata
  !insertmacro SP_REGISTER_MEDIA_SHELL_METADATA
  # Restore any original user override only after the system fallback runs.
  ${IfNot} ${SectionIsSelected} ${SEC_THUMBNAILS}
    Call RemoveThumbnailProvider
  ${EndIf}
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

# The setup window (tools/windows-setup) passes the choices made there.
Function SelectShortcutAndIcons
  ClearErrors
  ReadRegDWORD $1 HKCU "${FILE_CHOICES}" "OwnIcons"
  ${IfNot} ${Errors}
  ${AndIf} $1 == 0
    !insertmacro UnselectSection ${SEC_ICONS}
  ${EndIf}
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/ICONS=" $1
  ${IfNot} ${Errors}
    ${If} $1 == 0
      !insertmacro UnselectSection ${SEC_ICONS}
    ${Else}
      !insertmacro SelectSection ${SEC_ICONS}
    ${EndIf}
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/DESKTOP=" $1
  ${IfNot} ${Errors}
  ${AndIf} $1 == 0
    !insertmacro UnselectSection ${SEC_DESKTOP}
  ${EndIf}
  ClearErrors
FunctionEnd

# The player reads this value too when it registers its file types.
Function KeepIconChoice
  ${If} ${SectionIsSelected} ${SEC_ICONS}
    StrCpy $PlainIcons 0
    DeleteRegValue HKCU "${FILE_CHOICES}" "OwnIcons"
  ${Else}
    StrCpy $PlainIcons 1
    WriteRegDWORD HKCU "${FILE_CHOICES}" "OwnIcons" 0
  ${EndIf}
FunctionEnd

Function SelectInstalledComponents
  # Windows N may be missing Media Foundation. Check the native x64 DLLs
  # even when the installer itself runs under WOW64.
!if ${NSIS_PTR_SIZE} <= 4
  StrCpy $0 "$WINDIR\Sysnative"
!else
  StrCpy $0 "$SYSDIR"
!endif
  ${IfNot} ${FileExists} "$0\mfplat.dll"
  ${OrIfNot} ${FileExists} "$0\mfreadwrite.dll"
    SectionSetFlags ${SEC_THUMBNAILS} ${SF_RO}
    SectionSetText ${SEC_THUMBNAILS} "$(SassyPlayerThumbnailsMissing)"
    Return
  ${EndIf}
  !insertmacro SP_SELECT_THUMBNAILS
  # The setup window (tools/windows-setup) passes the choice made there.
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/THUMBNAILS=" $1
  ${IfNot} ${Errors}
    ${If} $1 == 1
      !insertmacro SelectSection ${SEC_THUMBNAILS}
    ${Else}
      !insertmacro UnselectSection ${SEC_THUMBNAILS}
    ${EndIf}
  ${EndIf}
  ClearErrors
FunctionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_PLAYER} "$(SassyPlayerComponent)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_DESKTOP} "$(SassyPlayerDesktopDescription)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_ICONS} "$(SassyPlayerIconsDescription)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_THUMBNAILS} "$(SassyPlayerThumbnailsDescription)"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  SetShellVarContext current
  SetRegView 64
  Call un.EnsureSassyPlayerStopped
  Call un.RemoveSassyPlayerMcp
  Call un.RemoveThumbnailProvider
  Call un.RemovePluginPackage
  Delete "$SMPROGRAMS\Sassy Player.lnk"
  Delete "$DESKTOP\Sassy Player.lnk"
  DeleteRegKey HKCU "${FILE_CHOICES}"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegValue HKCU "Software\RegisteredApplications" "${REGISTERED_APP_NAME}"
  DeleteRegKey HKCU "${CAPABILITIES}"
  DeleteRegKey HKCU "Software\Classes\${MEDIA_CLASS}"
  !insertmacro UnregisterMediaExtensions
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  Delete "$INSTDIR\licenses\SassyPlayer-LICENSE.txt"
  Delete "$INSTDIR\licenses\SassyPlayer-NOTICE.txt"
  Delete "$INSTDIR\licenses\libmpv-LGPL-3.0.txt"
  Delete "$INSTDIR\licenses\libmpv-LICENSE.LGPL"
  Delete "$INSTDIR\licenses\zstd-LICENSE.txt"
  RMDir "$INSTDIR\licenses"
  Delete "$INSTDIR\libmpv-2.dll"
  Delete "$INSTDIR\sassy-shortcut.ico"
  Delete "$INSTDIR\sassy-player.exe"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
