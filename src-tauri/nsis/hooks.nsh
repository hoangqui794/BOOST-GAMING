; ZapBoost is installed for the whole PC, in a folder only administrators can change. Up to v0.7.0
; it was installed for one user, and up to v0.5.5 it was called RiotBoost. The standard script
; treats those copies as separate apps: it would leave them behind and, being an update, create no
; shortcuts. These hooks carry shortcuts and the start-with-Windows choice over and remove the old
; copy. Settings stay in %LOCALAPPDATA%.
;
; The old copy is taken apart here instead of by its own uninstaller, because any program could
; have replaced that file and this installer runs as administrator.
!define RUNKEY "Software\Microsoft\Windows\CurrentVersion\Run"

; Puts the folder of a copy installed for the current user into $R0, or an empty string.
!macro FindUserCopy NAME
  ReadRegStr $R0 HKCU "${WINDOWSUNINSTKEY}\${NAME}" "InstallLocation"
  ; The location is stored in quotes.
  StrCpy $R1 $R0 1
  ${If} $R1 == '"'
    StrCpy $R0 $R0 -1 1
  ${EndIf}
  ${If} $R0 == $INSTDIR
    StrCpy $R0 ""
  ${EndIf}
!macroend

!macro CloseUserCopy NAME BINARY
  !insertmacro FindUserCopy "${NAME}"
  ${If} $R0 != ""
    !insertmacro CheckIfAppIsRunning "$R0\${BINARY}.exe" "${NAME}"
  ${EndIf}
!macroend

!macro ReplaceUserCopy NAME BINARY
  !insertmacro FindUserCopy "${NAME}"
  ${If} $R0 != ""
    StrCpy $R2 0
    StrCpy $R3 0
    SetShellVarContext current
    ${If} ${FileExists} "$SMPROGRAMS\${NAME}.lnk"
      Delete "$SMPROGRAMS\${NAME}.lnk"
      StrCpy $R2 1
    ${EndIf}
    ${If} ${FileExists} "$DESKTOP\${NAME}.lnk"
      Delete "$DESKTOP\${NAME}.lnk"
      StrCpy $R3 1
    ${EndIf}
    ; A taskbar pin is a shortcut too; point it at the new copy.
    StrCpy $R4 "$APPDATA\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\${NAME}.lnk"
    SetShellVarContext all
    ${If} ${FileExists} "$R4"
      !insertmacro SetShortcutTarget "$R4" "$INSTDIR\${MAINBINARYNAME}.exe"
    ${EndIf}

    ${If} $R2 = 1
    ${AndIfNot} ${FileExists} "$SMPROGRAMS\${PRODUCTNAME}.lnk"
      CreateShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
      !insertmacro SetLnkAppUserModelId "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    ${EndIf}
    ${If} $R3 = 1
    ${AndIfNot} ${FileExists} "$DESKTOP\${PRODUCTNAME}.lnk"
      CreateShortcut "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
      !insertmacro SetLnkAppUserModelId "$DESKTOP\${PRODUCTNAME}.lnk"
    ${EndIf}

    ReadRegStr $R1 HKCU "${RUNKEY}" "${NAME}"
    ${If} $R1 != ""
      DeleteRegValue HKCU "${RUNKEY}" "${NAME}"
      WriteRegStr HKCU "${RUNKEY}" "${PRODUCTNAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" --minimized'
    ${EndIf}

    Delete /REBOOTOK "$R0\${BINARY}.exe"
    Delete /REBOOTOK "$R0\uninstall.exe"
    ; Goes only when empty: settings and backups usually live here.
    RMDir "$R0"
    DeleteRegKey HKCU "${WINDOWSUNINSTKEY}\${NAME}"
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro CloseUserCopy "RiotBoost" "riotboost"
  !insertmacro CloseUserCopy "${PRODUCTNAME}" "${MAINBINARYNAME}"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro ReplaceUserCopy "RiotBoost" "riotboost"
  !insertmacro ReplaceUserCopy "${PRODUCTNAME}" "${MAINBINARYNAME}"
!macroend
