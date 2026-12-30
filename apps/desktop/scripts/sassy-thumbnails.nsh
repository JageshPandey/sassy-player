# The fixture redirects the entire extension, COM and preference namespace.
!ifdef SP_THUMBNAIL_FIXTURE
  !define SP_CLASSES "${SP_THUMBNAIL_FIXTURE}\Classes"
  !define SP_THUMBNAILS "${SP_THUMBNAIL_FIXTURE}\Thumbnails"
!else
  !define SP_CLASSES "Software\Classes"
  !define SP_THUMBNAILS "Software\SassyPlayer\Thumbnails"
!endif
!define SP_THUMBNAIL_CLSID "{1A6DC2C2-631B-4DDE-94E0-6ECBF7F13F0F}"
!define SP_THUMBNAIL_CLASS "${SP_CLASSES}\CLSID\${SP_THUMBNAIL_CLSID}"
!define SP_THUMBNAIL_FILE "sassy_thumbnail-${THUMBNAIL_ID}.dll"

LangString ThumbnailInstallFailed ${LANG_ENGLISH} "Could not install the File Explorer thumbnail provider. Retry or run setup without this component."

!macro SP_SELECT_THUMBNAILS
  ReadRegDWORD $0 HKCU "${SP_THUMBNAILS}" "Enabled"
  ${If} $0 == 1
    !insertmacro SelectSection ${SEC_THUMBNAILS}
  ${EndIf}
!macroend

!macro SP_THUMBNAIL_FORMATS Action
  !insertmacro ${Action} "mp4"
  !insertmacro ${Action} "m4v"
  !insertmacro ${Action} "mov"
  !insertmacro ${Action} "mkv"
  !insertmacro ${Action} "webm"
!macroend

!macro SP_CLAIM_THUMBNAIL EXT
  !define Handler ".${EXT}\ShellEx\${SP_THUMBNAIL_HANDLER_GUID}"
  # Never override other providers, including ones installed for all users.
!ifdef SP_THUMBNAIL_FIXTURE
  ReadRegStr $0 HKCU "${SP_CLASSES}\${Handler}" ""
!else
  ReadRegStr $0 HKCR "${Handler}" ""
!endif
  ${If} $0 == ""
  ${OrIf} $0 == "${SP_PROPERTY_THUMBNAIL_HANDLER_CLSID}"
    # Save only the per-user override. Deleting it must reveal HKLM again.
    ReadRegStr $0 HKCU "${SP_CLASSES}\${Handler}" ""
    ClearErrors
    WriteRegStr HKCU "${SP_THUMBNAILS}\Previous" "${EXT}" "$0"
    ${IfNot} ${Errors}
      WriteRegStr HKCU "${SP_CLASSES}\${Handler}" "" "${SP_THUMBNAIL_CLSID}"
    ${EndIf}
  ${EndIf}
  !undef Handler
!macroend

!macro SP_RELEASE_THUMBNAIL EXT
  !define Handler "${SP_CLASSES}\.${EXT}\ShellEx\${SP_THUMBNAIL_HANDLER_GUID}"
  ReadRegStr $0 HKCU "${Handler}" ""
  ${If} $0 == "${SP_THUMBNAIL_CLSID}"
    ReadRegStr $0 HKCU "${SP_THUMBNAILS}\Previous" "${EXT}"
    ${If} $0 == "${SP_PROPERTY_THUMBNAIL_HANDLER_CLSID}"
      WriteRegStr HKCU "${Handler}" "" "$0"
    ${Else}
      DeleteRegValue HKCU "${Handler}" ""
      DeleteRegKey /ifempty HKCU "${Handler}"
      DeleteRegKey /ifempty HKCU "${SP_CLASSES}\.${EXT}\ShellEx"
    ${EndIf}
  ${EndIf}
  !undef Handler
!macroend

Function InstallThumbnailProvider
  # An in-use DLL in the COM surrogate is never overwritten. Different builds
  # coexist until the old library is released, even at the same product version.
  SetOutPath "$INSTDIR\thumbnails"
  StrCpy $0 "$INSTDIR\thumbnails\${SP_THUMBNAIL_FILE}"
  StrCpy $7 0
  Call HashSassyPlayerFile
  StrCmp $6 "${THUMBNAIL_SHA256}" register
stage:
  ClearErrors
  SetOverwrite try
  File /oname=${SP_THUMBNAIL_FILE} "${THUMBNAIL_DLL}"
  SetOverwrite on
  IfErrors failed
  StrCpy $0 "$INSTDIR\thumbnails\${SP_THUMBNAIL_FILE}"
  Call HashSassyPlayerFile
  StrCmp $6 "${THUMBNAIL_SHA256}" 0 failed
register:
  # Use the default isolated IInitializeWithStream host.
  ClearErrors
  WriteRegStr HKCU "${SP_THUMBNAIL_CLASS}\InprocServer32" "ThreadingModel" "Apartment"
  WriteRegStr HKCU "${SP_THUMBNAIL_CLASS}\InprocServer32" "" "$INSTDIR\thumbnails\${SP_THUMBNAIL_FILE}"
  WriteRegDWORD HKCU "${SP_THUMBNAILS}" "Enabled" 1
  IfErrors failed
  !insertmacro SP_THUMBNAIL_FORMATS SP_CLAIM_THUMBNAIL
  SetOutPath "$INSTDIR"
  # Old DLLs can still be mapped. A later setup retries cleanup without ever
  # terminating Explorer or the shared surrogate.
  FindFirst $0 $1 "$INSTDIR\thumbnails\sassy_thumbnail-????????????????.dll"
  ${DoWhile} $1 != ""
    ${If} $1 != "${SP_THUMBNAIL_FILE}"
      Delete "$INSTDIR\thumbnails\$1"
    ${EndIf}
    FindNext $0 $1
  ${Loop}
  FindClose $0
  ClearErrors
  Return
failed:
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(ThumbnailInstallFailed)" /SD IDCANCEL IDRETRY stage
  SetErrorLevel 2
  Abort
FunctionEnd

!macro SP_REMOVE_THUMBNAILS PREFIX
Function ${PREFIX}RemoveThumbnailProvider
  ReadRegDWORD $0 HKCU "${SP_THUMBNAILS}" "Enabled"
  ${If} $0 == 1
    !insertmacro SP_THUMBNAIL_FORMATS SP_RELEASE_THUMBNAIL
    DeleteRegKey HKCU "${SP_THUMBNAIL_CLASS}"
    DeleteRegKey HKCU "${SP_THUMBNAILS}"
    Delete "$INSTDIR\thumbnails\sassy_thumbnail-????????????????.dll"
    RMDir "$INSTDIR\thumbnails"
  ${EndIf}
  ClearErrors
FunctionEnd
!macroend
!insertmacro SP_REMOVE_THUMBNAILS ""
!insertmacro SP_REMOVE_THUMBNAILS "un."
