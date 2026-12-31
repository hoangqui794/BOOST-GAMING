; ZapBoost was called RiotBoost up to v0.5.5. An update installs it under the new name, which the
; standard script treats as a separate app: it would leave the old one behind and, being an
; update, create no shortcuts. This hook carries shortcuts and the start-with-Windows choice
; over, then removes the old app. Its data stays: ZapBoost imports it on first start.
!define LEGACY_NAME "RiotBoost"
!define LEGACY_UNINSTKEY "${WINDOWSUNINSTKEY}\${LEGACY_NAME}"
!define RUNKEY "Software\Microsoft\Windows\CurrentVersion\Run"

!macro NSIS_HOOK_POSTINSTALL
  ReadRegStr $R0 HKCU "${LEGACY_UNINSTKEY}" "InstallLocation"
  ; The location is stored in quotes.
  StrCpy $R1 $R0 1
  ${If} $R1 == '"'
    StrCpy $R0 $R0 -1 1
  ${EndIf}

  ${If} $R0 != ""
    ${If} ${FileExists} "$SMPROGRAMS\${LEGACY_NAME}.lnk"
    ${AndIfNot} ${FileExists} "$SMPROGRAMS\${PRODUCTNAME}.lnk"
      CreateShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
      !insertmacro SetLnkAppUserModelId "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    ${EndIf}
    ${If} ${FileExists} "$DESKTOP\${LEGACY_NAME}.lnk"
    ${AndIfNot} ${FileExists} "$DESKTOP\${PRODUCTNAME}.lnk"
      CreateShortcut "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
      !insertmacro SetLnkAppUserModelId "$DESKTOP\${PRODUCTNAME}.lnk"
    ${EndIf}

    ReadRegStr $R1 HKCU "${RUNKEY}" "${LEGACY_NAME}"
    ${If} $R1 != ""
      WriteRegStr HKCU "${RUNKEY}" "${PRODUCTNAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" --minimized'
    ${EndIf}

    ${If} ${FileExists} "$R0\uninstall.exe"
      ; `_?=` makes the uninstaller run in place, so ExecWait really waits for it.
      ClearErrors
      ExecWait '"$R0\uninstall.exe" /S _?=$R0' $R1
      ${IfNot} ${Errors}
      ${AndIf} $R1 = 0
        Delete "$R0\uninstall.exe"
        RMDir "$R0"
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend
