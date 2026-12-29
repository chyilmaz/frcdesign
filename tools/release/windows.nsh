; Additions to the installer of the Tauri bundler. Everything is below HKEY_CURRENT_USER.
; A project is a directory, and Windows opens only files by their extension. So a directory whose name ends with .frcdesign
; gets an entry in its context menu. The normal double click still shows the content.
!define PROJECTVERB "Software\Classes\Directory\shell\FRCDesign"

!macro NSIS_HOOK_POSTINSTALL
  ${If} $LANGUAGE == 1055
    WriteRegStr HKCU "${PROJECTVERB}" "" "FRCDesign ile aç"
  ${Else}
    WriteRegStr HKCU "${PROJECTVERB}" "" "Open with FRCDesign"
  ${EndIf}
  WriteRegStr HKCU "${PROJECTVERB}" "Icon" '"$INSTDIR\${MAINBINARYNAME}.exe"'
  WriteRegStr HKCU "${PROJECTVERB}" "AppliesTo" 'System.FileName:~>".frcdesign"'
  WriteRegStr HKCU "${PROJECTVERB}\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey HKCU "${PROJECTVERB}"
!macroend
