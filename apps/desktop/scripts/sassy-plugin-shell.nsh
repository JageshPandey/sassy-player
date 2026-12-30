# Plugin packages are documents. Never register them as playable media.
!define SP_PACKAGE_ID "SassyPlayer.PluginPackage"
!define SP_PACKAGE_KEY "${SP_CLASSES}\${SP_PACKAGE_ID}"
!define SP_PACKAGE_EXT "${SP_CLASSES}\.sassyplugin"
!define SP_PACKAGE_VERB "${SP_CLASSES}\SystemFileAssociations\.sassyplugin\shell\SassyPlayer.Preview"
!define SP_PREVIEW_ID "{59E7044C-6E17-484D-A857-788246673621}"
!define SP_PREVIEW_KEY "${SP_CLASSES}\CLSID\${SP_PREVIEW_ID}"
!define SP_PREVIEW_FILE "sassy_plugin_preview-${PLUGIN_PREVIEW_ID}.dll"
!ifdef SP_PLUGIN_FIXTURE
  !define SP_PREVIEW_LIST "${SP_PLUGIN_FIXTURE}\PreviewHandlers"
!else
  !define SP_PREVIEW_LIST "Software\Microsoft\Windows\CurrentVersion\PreviewHandlers"
!endif

LangString PluginPackageType ${LANG_ENGLISH} "Sassy Player plugin package"
LangString PluginPreviewInstall ${LANG_ENGLISH} "Preview and install with Sassy Player"
LangString PluginPreviewFailure ${LANG_ENGLISH} "Could not install the plugin package preview handler. Close the Explorer preview pane and retry."

# Remove the file ending of version 3.10 and older. Those packages no longer open.
!macro SP_FORGET_OLD_PACKAGES
  ReadRegStr $0 HKCU "${SP_CLASSES}\.opplugin" ""
  ${If} $0 == "${SP_PACKAGE_ID}"
    DeleteRegValue HKCU "${SP_CLASSES}\.opplugin" ""
  ${EndIf}
  DeleteRegValue HKCU "${SP_CLASSES}\.opplugin\OpenWithProgids" "${SP_PACKAGE_ID}"
  DeleteRegKey /ifempty HKCU "${SP_CLASSES}\.opplugin\OpenWithProgids"
  DeleteRegKey /ifempty HKCU "${SP_CLASSES}\.opplugin"
  DeleteRegKey HKCU "${SP_CLASSES}\SystemFileAssociations\.opplugin\shell\SassyPlayer.Preview"
  DeleteRegKey /ifempty HKCU "${SP_CLASSES}\SystemFileAssociations\.opplugin\shell"
  DeleteRegKey /ifempty HKCU "${SP_CLASSES}\SystemFileAssociations\.opplugin"
  DeleteRegValue HKCU "${CAPABILITIES}\FileAssociations" ".opplugin"
  ClearErrors
!macroend

Function InstallPluginPackage
  SetOutPath "$INSTDIR\shell"
  File /oname=sassy-plugin.ico "${PLUGIN_ICON}"
  StrCpy $0 "$INSTDIR\shell\${SP_PREVIEW_FILE}"
  StrCpy $7 0
  Call HashSassyPlayerFile
  StrCmp $6 "${PLUGIN_PREVIEW_SHA256}" register
stage:
  ClearErrors
  SetOverwrite try
  File /oname=${SP_PREVIEW_FILE} "${PLUGIN_PREVIEW_DLL}"
  SetOverwrite on
  IfErrors failed
  StrCpy $0 "$INSTDIR\shell\${SP_PREVIEW_FILE}"
  Call HashSassyPlayerFile
  StrCmp $6 "${PLUGIN_PREVIEW_SHA256}" 0 failed
register:
  ReadRegStr $0 HKCU "${SP_CLASSES}\sassyplayer\shell\open\command" ""
  ${If} $0 == ""
    WriteRegStr HKCU "${SP_CLASSES}\sassyplayer" "" "URL:SassyPlayer"
    WriteRegStr HKCU "${SP_CLASSES}\sassyplayer" "URL Protocol" ""
    WriteRegStr HKCU "${SP_CLASSES}\sassyplayer\shell\open\command" "" '"$INSTDIR\sassy-player.exe" --market-url "%1"'
  ${EndIf}
  !insertmacro SP_FORGET_OLD_PACKAGES
  # Leave other applications and Explorer's UserChoice untouched.
!ifdef SP_PLUGIN_FIXTURE
  ReadRegStr $0 HKCU "${SP_PACKAGE_EXT}" ""
!else
  ReadRegStr $0 HKCR ".sassyplugin" ""
!endif
  ClearErrors
  ${If} $0 == ""
    WriteRegStr HKCU "${SP_PACKAGE_EXT}" "" "${SP_PACKAGE_ID}"
  ${EndIf}
  WriteRegStr HKCU "${SP_PACKAGE_EXT}\OpenWithProgids" "${SP_PACKAGE_ID}" ""
  WriteRegStr HKCU "${CAPABILITIES}\FileAssociations" ".sassyplugin" "${SP_PACKAGE_ID}"
  WriteRegStr HKCU "${SP_PACKAGE_KEY}" "" "$(PluginPackageType)"
  WriteRegStr HKCU "${SP_PACKAGE_KEY}" "InfoTip" "prop:System.ItemTypeText;System.Size;System.DateModified"
  WriteRegStr HKCU "${SP_PACKAGE_KEY}" "PreviewDetails" "prop:System.ItemNameDisplay;System.Size;System.DateModified"
  WriteRegStr HKCU "${SP_PACKAGE_KEY}\DefaultIcon" "" '"$INSTDIR\shell\sassy-plugin.ico",0'
  WriteRegStr HKCU "${SP_PACKAGE_KEY}\shell" "" "open"
  WriteRegStr HKCU "${SP_PACKAGE_KEY}\shell\open" "MultiSelectModel" "Single"
  WriteRegStr HKCU "${SP_PACKAGE_KEY}\shell\open\command" "" '"$INSTDIR\sassy-player.exe" "%1"'
  # Keep the explicit verb even when a different application owns .sassyplugin.
  WriteRegStr HKCU "${SP_PACKAGE_VERB}" "" "$(PluginPreviewInstall)"
  WriteRegStr HKCU "${SP_PACKAGE_VERB}" "Icon" '"$INSTDIR\shell\sassy-plugin.ico",0'
  WriteRegStr HKCU "${SP_PACKAGE_VERB}" "MultiSelectModel" "Single"
  WriteRegStr HKCU "${SP_PACKAGE_VERB}\command" "" '"$INSTDIR\sassy-player.exe" "%1"'

  # Use the 64-bit low-integrity Prevhost surrogate with IInitializeWithStream.
  WriteRegStr HKCU "${SP_PREVIEW_KEY}" "" "Sassy Player Plugin Preview"
  WriteRegStr HKCU "${SP_PREVIEW_KEY}" "AppID" "{6D2B5079-2F0B-48DD-AB7F-97CEC514D30B}"
  WriteRegStr HKCU "${SP_PREVIEW_KEY}\ProgID" "" "${SP_PACKAGE_ID}"
  WriteRegStr HKCU "${SP_PREVIEW_KEY}\VersionIndependentProgID" "" "${SP_PACKAGE_ID}"
  WriteRegStr HKCU "${SP_PREVIEW_KEY}\InprocServer32" "ThreadingModel" "Apartment"
  WriteRegStr HKCU "${SP_PREVIEW_KEY}\InprocServer32" "" "$INSTDIR\shell\${SP_PREVIEW_FILE}"
  WriteRegStr HKCU "${SP_PREVIEW_LIST}" "${SP_PREVIEW_ID}" "Sassy Player Plugin Preview"
  WriteRegStr HKCU "${SP_PACKAGE_KEY}\ShellEx\{8895B1C6-B41F-4C1C-A562-0D564250836F}" "" "${SP_PREVIEW_ID}"
  IfErrors failed
  SetOutPath "$INSTDIR"
  # An older build can still be mapped. Retry cleanup on a later upgrade.
  FindFirst $0 $1 "$INSTDIR\shell\sassy_plugin_preview-????????????????.dll"
  ${DoWhile} $1 != ""
    ${If} $1 != "${SP_PREVIEW_FILE}"
      Delete "$INSTDIR\shell\$1"
    ${EndIf}
    FindNext $0 $1
  ${Loop}
  FindClose $0
  ClearErrors
  Return
failed:
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(PluginPreviewFailure)" /SD IDCANCEL IDRETRY stage
  SetErrorLevel 2
  Abort
FunctionEnd

Function un.RemovePluginPackage
  !insertmacro SP_FORGET_OLD_PACKAGES
  ReadRegStr $0 HKCU "${SP_CLASSES}\sassyplayer\shell\open\command" ""
  ${If} $0 == '"$INSTDIR\sassy-player.exe" --market-url "%1"'
    DeleteRegKey HKCU "${SP_CLASSES}\sassyplayer"
  ${EndIf}
  ReadRegStr $0 HKCU "${SP_PACKAGE_VERB}\command" ""
  ${If} $0 == '"$INSTDIR\sassy-player.exe" "%1"'
    DeleteRegKey HKCU "${SP_PACKAGE_VERB}"
    DeleteRegKey /ifempty HKCU "${SP_CLASSES}\SystemFileAssociations\.sassyplugin\shell"
    DeleteRegKey /ifempty HKCU "${SP_CLASSES}\SystemFileAssociations\.sassyplugin"
  ${EndIf}
  ReadRegStr $0 HKCU "${SP_PACKAGE_KEY}\shell\open\command" ""
  ${If} $0 == '"$INSTDIR\sassy-player.exe" "%1"'
    ReadRegStr $0 HKCU "${SP_PACKAGE_EXT}" ""
    ${If} $0 == "${SP_PACKAGE_ID}"
      DeleteRegValue HKCU "${SP_PACKAGE_EXT}" ""
    ${EndIf}
    DeleteRegValue HKCU "${SP_PACKAGE_EXT}\OpenWithProgids" "${SP_PACKAGE_ID}"
    DeleteRegKey /ifempty HKCU "${SP_PACKAGE_EXT}\OpenWithProgids"
    DeleteRegKey /ifempty HKCU "${SP_PACKAGE_EXT}"
    DeleteRegKey HKCU "${SP_PACKAGE_KEY}"
    DeleteRegValue HKCU "${CAPABILITIES}\FileAssociations" ".sassyplugin"
  ${EndIf}
  ReadRegStr $0 HKCU "${SP_PREVIEW_KEY}\InprocServer32" ""
  ${If} $0 == "$INSTDIR\shell\${SP_PREVIEW_FILE}"
    DeleteRegKey HKCU "${SP_PREVIEW_KEY}"
    DeleteRegValue HKCU "${SP_PREVIEW_LIST}" "${SP_PREVIEW_ID}"
  ${EndIf}
  Delete "$INSTDIR\shell\sassy-plugin.ico"
  Delete "$INSTDIR\shell\sassy_plugin_preview-????????????????.dll"
  RMDir "$INSTDIR\shell"
  ClearErrors
FunctionEnd
