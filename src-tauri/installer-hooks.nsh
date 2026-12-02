!include "x64.nsh"
!macro NSIS_HOOK_PREINSTALL
  ${DisableX64FSRedirection}
  IfFileExists "$SYSDIR\quietkey-cli.exe" 0 qk_preinstall_done
  IfFileExists "$INSTDIR\quietkey-cli.exe" 0 qk_preinstall_conflict
  nsExec::ExecToStack '"$SYSDIR\fc.exe" /b "$SYSDIR\quietkey-cli.exe" "$INSTDIR\quietkey-cli.exe"'
  Pop $0
  Pop $1
  StrCmp $0 0 qk_preinstall_done
qk_preinstall_conflict:
  ${EnableX64FSRedirection}
  MessageBox MB_OK|MB_ICONSTOP "Existing System32 quietkey-cli.exe cannot be verified; installation stopped."
  Abort
qk_preinstall_done:
  ${EnableX64FSRedirection}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  File /oname=quietkey-cli.exe "${__FILEDIR__}\..\..\quietkey-cli.exe"
  ${DisableX64FSRedirection}
  ClearErrors
  CopyFiles /SILENT "$PLUGINSDIR\quietkey-cli.exe" "$INSTDIR\quietkey-cli.exe"
  IfErrors qk_copy_failed
  CopyFiles /SILENT "$PLUGINSDIR\quietkey-cli.exe" "$SYSDIR\quietkey-cli.exe"
  IfErrors qk_copy_failed qk_copy_done
qk_copy_failed:
  ${EnableX64FSRedirection}
  MessageBox MB_OK|MB_ICONSTOP "Could not install quietkey-cli in System32."
  Abort
qk_copy_done:
  ${EnableX64FSRedirection}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${DisableX64FSRedirection}
  IfFileExists "$INSTDIR\quietkey-cli.exe" 0 qk_uninstall_done
  IfFileExists "$SYSDIR\quietkey-cli.exe" 0 qk_uninstall_local
  nsExec::ExecToStack '"$SYSDIR\fc.exe" /b "$INSTDIR\quietkey-cli.exe" "$SYSDIR\quietkey-cli.exe"'
  Pop $0
  Pop $1
  StrCmp $0 "0" 0 qk_uninstall_local
  Delete "$SYSDIR\quietkey-cli.exe"
qk_uninstall_local:
  Delete "$INSTDIR\quietkey-cli.exe"
qk_uninstall_done:
  ${EnableX64FSRedirection}
!macroend
