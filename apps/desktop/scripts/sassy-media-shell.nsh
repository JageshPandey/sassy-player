!define SP_THUMBNAIL_HANDLER_GUID "{e357fccd-a995-4576-b01f-234630154e96}"
!define SP_LEGACY_IMAGE_HANDLER_GUID "{BB2E617C-0920-11D1-9A0B-00C04FC2D6C1}"
!define SP_PROPERTY_THUMBNAIL_HANDLER_CLSID "{9DBD2C50-62AD-11D0-B806-00C04FD706EC}"

# Keep system and third-party providers. This must match registration.rs.
!macro SP_FALLBACK_THUMBNAIL EXT GUID
  ClearErrors
  ReadRegStr $0 HKCR ".${EXT}\ShellEx\${GUID}" ""
  IfErrors 0 +2
    WriteRegStr HKCU "Software\Classes\.${EXT}\ShellEx\${GUID}" "" "${SP_PROPERTY_THUMBNAIL_HANDLER_CLSID}"
!macroend

!macro SP_REGISTER_MEDIA_TYPE EXT MIME KIND
  WriteRegStr HKCU "Software\Classes\.${EXT}" "PerceivedType" "${KIND}"
  WriteRegStr HKCU "Software\Classes\.${EXT}" "Content Type" "${MIME}"
  !insertmacro SP_FALLBACK_THUMBNAIL "${EXT}" "${SP_THUMBNAIL_HANDLER_GUID}"
  !insertmacro SP_FALLBACK_THUMBNAIL "${EXT}" "${SP_LEGACY_IMAGE_HANDLER_GUID}"
!macroend

!macro SP_REGISTER_MEDIA_SHELL_METADATA
  !insertmacro SP_REGISTER_MEDIA_TYPE "3gp" "video/3gpp" "video"
  !insertmacro SP_REGISTER_MEDIA_TYPE "avi" "video/avi" "video"
  !insertmacro SP_REGISTER_MEDIA_TYPE "flv" "video/x-flv" "video"
  !insertmacro SP_REGISTER_MEDIA_TYPE "m2ts" "video/vnd.dlna.mpeg-tts" "video"
  !insertmacro SP_REGISTER_MEDIA_TYPE "m4v" "video/mp4" "video"
  !insertmacro SP_REGISTER_MEDIA_TYPE "mkv" "video/x-matroska" "video"
  !insertmacro SP_REGISTER_MEDIA_TYPE "mov" "video/quicktime" "video"
  !insertmacro SP_REGISTER_MEDIA_TYPE "mp4" "video/mp4" "video"
  !insertmacro SP_REGISTER_MEDIA_TYPE "mpeg" "video/mpeg" "video"
  !insertmacro SP_REGISTER_MEDIA_TYPE "mpg" "video/mpeg" "video"
  !insertmacro SP_REGISTER_MEDIA_TYPE "ogv" "video/ogg" "video"
  !insertmacro SP_REGISTER_MEDIA_TYPE "webm" "video/webm" "video"
  !insertmacro SP_REGISTER_MEDIA_TYPE "wmv" "video/x-ms-wmv" "video"

  !insertmacro SP_REGISTER_MEDIA_TYPE "aac" "audio/aac" "audio"
  !insertmacro SP_REGISTER_MEDIA_TYPE "flac" "audio/flac" "audio"
  !insertmacro SP_REGISTER_MEDIA_TYPE "m4a" "audio/mp4" "audio"
  !insertmacro SP_REGISTER_MEDIA_TYPE "mp3" "audio/mpeg" "audio"
  !insertmacro SP_REGISTER_MEDIA_TYPE "oga" "audio/ogg" "audio"
  !insertmacro SP_REGISTER_MEDIA_TYPE "ogg" "audio/ogg" "audio"
  !insertmacro SP_REGISTER_MEDIA_TYPE "opus" "audio/ogg" "audio"
  !insertmacro SP_REGISTER_MEDIA_TYPE "wav" "audio/wav" "audio"
!macroend
