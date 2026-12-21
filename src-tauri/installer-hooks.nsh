!define QUIET_KEY_CLI "quiet-key-cli.exe"
!define QUIET_KEY_LEGACY_CLI "quietkey-cli.exe"
!define QUIET_KEY_LANGUAGE_FILE "install-language.txt"
!define QUIET_KEY_CHINESE_NAME "密钥管家"
!define QUIET_KEY_CHINESE_LANGUAGE 2052

Var QuietKeySystemDir
Var QuietKeyPreviousDir
Var QuietKeyReplaceCli
Var QuietKeyLanguage
Var QuietKeyShortcutName
Var QuietKeyOtherShortcutName
Var QuietKeyShortcutTarget

!macro QuietKeySystemDirectory
  ; The NSIS stub is 32-bit. Sysnative reaches the native System32 directory.
  StrCpy $QuietKeySystemDir "$WINDIR\System32"
  ${If} ${IsWow64}
    StrCpy $QuietKeySystemDir "$WINDIR\Sysnative"
  ${EndIf}
!macroend

!macro QuietKeyCompareCli name installDir
  ; The native fc.exe process resolves System32 directly.
  nsExec::Exec '"$QuietKeySystemDir\fc.exe" /b "$WINDIR\System32\${name}" "${installDir}\${name}"'
  Pop $0
!macroend

!macro QuietKeyRemoveOwnedCli name installDir
  ${If} ${FileExists} "${installDir}\${name}"
  ${AndIf} ${FileExists} "$QuietKeySystemDir\${name}"
    !insertmacro QuietKeyCompareCli "${name}" "${installDir}"
    ${If} $0 == 0
      ClearErrors
      Delete "$QuietKeySystemDir\${name}"
      ${IfNot} ${Errors}
        Delete "${installDir}\${name}"
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

!macro QuietKeyInstallError english chinese
  ${If} $LANGUAGE = ${QUIET_KEY_CHINESE_LANGUAGE}
    MessageBox MB_OK|MB_ICONSTOP "${chinese}" /SD IDOK
  ${Else}
    MessageBox MB_OK|MB_ICONSTOP "${english}" /SD IDOK
  ${EndIf}
  SetErrorLevel 2
  Abort
!macroend

!macro QuietKeyLocalizeShortcut folder
  ${If} ${FileExists} "${folder}\$QuietKeyOtherShortcutName.lnk"
    !insertmacro IsShortcutTarget "${folder}\$QuietKeyOtherShortcutName.lnk" "$QuietKeyShortcutTarget"
    Pop $0
    ${If} $0 = 1
      ${IfNot} ${FileExists} "${folder}\$QuietKeyShortcutName.lnk"
        Rename "${folder}\$QuietKeyOtherShortcutName.lnk" "${folder}\$QuietKeyShortcutName.lnk"
      ${Else}
        !insertmacro IsShortcutTarget "${folder}\$QuietKeyShortcutName.lnk" "$QuietKeyShortcutTarget"
        Pop $0
        ${If} $0 = 1
          Delete "${folder}\$QuietKeyOtherShortcutName.lnk"
        ${EndIf}
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

Function .onGUIEnd
  ; The finish page creates the optional desktop shortcut after POSTINSTALL.
  ${If} $QuietKeyShortcutTarget != ""
    !insertmacro QuietKeyLocalizeShortcut "$DESKTOP"
  ${EndIf}
FunctionEnd

!macro NSIS_HOOK_PREINSTALL
  !insertmacro QuietKeySystemDirectory
  ReadRegStr $QuietKeyPreviousDir SHCTX "${MANUPRODUCTKEY}" ""
  StrCpy $QuietKeyReplaceCli 0
  ${If} ${FileExists} "$QuietKeySystemDir\${QUIET_KEY_CLI}"
    StrCpy $0 1
    ${If} $QuietKeyPreviousDir != ""
    ${AndIf} ${FileExists} "$QuietKeyPreviousDir\${QUIET_KEY_CLI}"
      !insertmacro QuietKeyCompareCli "${QUIET_KEY_CLI}" "$QuietKeyPreviousDir"
    ${EndIf}
    ${If} $0 != 0
      !insertmacro QuietKeyInstallError "An unrelated quiet-key-cli.exe already exists in System32." "System32 中已有其他程序的 quiet-key-cli.exe。"
    ${EndIf}
    ; MOVEFILE_REPLACE_EXISTING is allowed only for the verified CLI.
    StrCpy $QuietKeyReplaceCli 1
    ${If} $QuietKeyPreviousDir == $INSTDIR
      InitPluginsDir
      System::Call 'kernel32::CopyFileW(w "$INSTDIR\${QUIET_KEY_CLI}", w "$PLUGINSDIR\${QUIET_KEY_CLI}", i 0) i.r0'
      ${If} $0 = 0
        !insertmacro QuietKeyInstallError "Could not back up the installed CLI." "无法备份已安装的命令行工具。"
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Tauri extracts the Cargo binary into INSTDIR before this hook runs.
  ClearErrors
  StrCpy $1 ""
  GetTempFileName $1 "$QuietKeySystemDir"
  ${If} ${Errors}
    StrCpy $0 0
  ${Else}
    System::Call 'kernel32::CopyFileW(w "$INSTDIR\${QUIET_KEY_CLI}", w "$1", i 0) i.r0'
    ${If} $0 != 0
      System::Call 'kernel32::MoveFileExW(w "$1", w "$QuietKeySystemDir\${QUIET_KEY_CLI}", i $QuietKeyReplaceCli) i.r0'
    ${EndIf}
  ${EndIf}
  ${If} $0 = 0
    ${If} $1 != ""
      Delete "$1"
    ${EndIf}
    ${If} $QuietKeyReplaceCli = 1
    ${AndIf} $QuietKeyPreviousDir == $INSTDIR
      ; Keep the byte-for-byte ownership check valid for a later retry.
      System::Call 'kernel32::CopyFileW(w "$PLUGINSDIR\${QUIET_KEY_CLI}", w "$INSTDIR\${QUIET_KEY_CLI}", i 0)'
    ${EndIf}
    !insertmacro QuietKeyInstallError "Could not install quiet-key-cli.exe in System32." "无法将 quiet-key-cli.exe 安装到 System32。"
  ${EndIf}

  ${If} $QuietKeyPreviousDir != ""
    !insertmacro QuietKeyRemoveOwnedCli "${QUIET_KEY_LEGACY_CLI}" "$QuietKeyPreviousDir"
  ${EndIf}

  StrCpy $QuietKeyLanguage "en"
  ${If} $LANGUAGE = ${QUIET_KEY_CHINESE_LANGUAGE}
    StrCpy $QuietKeyLanguage "zh-CN"
  ${EndIf}
  ; A silent upgrade has no selection page. Keep the previous explicit choice.
  ${If} ${Silent}
  ${OrIf} $UpdateMode = 1
    ClearErrors
    FileOpen $0 "$INSTDIR\${QUIET_KEY_LANGUAGE_FILE}" r
    ${IfNot} ${Errors}
      FileRead $0 $1
      FileClose $0
      ${If} $1 == "en"
      ${OrIf} $1 == "zh-CN"
        StrCpy $QuietKeyLanguage $1
      ${EndIf}
    ${EndIf}
  ${EndIf}
  ClearErrors
  StrCpy $1 ""
  GetTempFileName $1 "$INSTDIR"
  ${IfNot} ${Errors}
    FileOpen $0 "$1" w
  ${EndIf}
  ${IfNot} ${Errors}
    FileWrite $0 $QuietKeyLanguage
    FileClose $0
  ${EndIf}
  ${IfNot} ${Errors}
    System::Call 'kernel32::MoveFileExW(w "$1", w "$INSTDIR\${QUIET_KEY_LANGUAGE_FILE}", i 1) i.r0'
  ${Else}
    StrCpy $0 0
  ${EndIf}
  ${If} $0 = 0
    ${If} $1 != ""
      Delete "$1"
    ${EndIf}
    !insertmacro QuietKeyInstallError "Could not save the installation language." "无法保存安装语言。"
  ${EndIf}

  StrCpy $QuietKeyShortcutTarget "$INSTDIR\${MAINBINARYNAME}.exe"
  StrCpy $QuietKeyShortcutName "${PRODUCTNAME}"
  StrCpy $QuietKeyOtherShortcutName "${QUIET_KEY_CHINESE_NAME}"
  ${If} $QuietKeyLanguage == "zh-CN"
    StrCpy $QuietKeyShortcutName "${QUIET_KEY_CHINESE_NAME}"
    StrCpy $QuietKeyOtherShortcutName "${PRODUCTNAME}"
  ${EndIf}
  !insertmacro QuietKeyLocalizeShortcut "$SMPROGRAMS"
  !insertmacro QuietKeyLocalizeShortcut "$DESKTOP"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro QuietKeySystemDirectory
  ${If} ${FileExists} "$INSTDIR\${QUIET_KEY_CLI}"
    InitPluginsDir
    ; Keep the bundled copy available for verification after Tauri removes it.
    System::Call 'kernel32::CopyFileW(w "$INSTDIR\${QUIET_KEY_CLI}", w "$PLUGINSDIR\${QUIET_KEY_CLI}", i 0)'
  ${EndIf}
!macroend

!macro QuietKeyRemoveChineseShortcut folder
  ${If} ${FileExists} "${folder}\${QUIET_KEY_CHINESE_NAME}.lnk"
    !insertmacro IsShortcutTarget "${folder}\${QUIET_KEY_CHINESE_NAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $0
    ${If} $0 = 1
      !insertmacro UnpinShortcut "${folder}\${QUIET_KEY_CHINESE_NAME}.lnk"
      Delete "${folder}\${QUIET_KEY_CHINESE_NAME}.lnk"
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $PLUGINSDIR != ""
    !insertmacro QuietKeyRemoveOwnedCli "${QUIET_KEY_CLI}" "$PLUGINSDIR"
  ${EndIf}
  !insertmacro QuietKeyRemoveOwnedCli "${QUIET_KEY_LEGACY_CLI}" "$INSTDIR"
  Delete "$INSTDIR\${QUIET_KEY_LANGUAGE_FILE}"
  RMDir "$INSTDIR"
  ${If} $UpdateMode <> 1
    ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "QuietKey"
    ${If} $0 == "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" --autostart"
      DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "QuietKey"
    ${EndIf}
    SetShellVarContext all
    !insertmacro QuietKeyRemoveChineseShortcut "$SMPROGRAMS"
    !insertmacro QuietKeyRemoveChineseShortcut "$DESKTOP"
  ${EndIf}
!macroend
