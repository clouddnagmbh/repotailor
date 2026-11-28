; SPDX-License-Identifier: Apache-2.0
; Copyright 2026 The RepoTailor Authors
;
; NSIS hooks of the RepoTailor installer (wave 4, strand H): put the install folder, which holds
; `repotailor.exe`, on the PATH of the current user (HKCU\Environment, no administrator needed) and
; take it off again when uninstalling. Plain NSIS, no plugin: ";<dir>;" is searched in ";<PATH>;".
; Wave 7, strand D: the same hooks register the `repotailor://` URL protocol and the entries
; "Open in RepoTailor" on folders and on the background of a folder (HKCU\Software\Classes, no
; administrator needed) and remove them again when uninstalling. The app gets the folder or the
; link as its first argument and hands it to the running instance.
; Referenced by apps/desktop/src-tauri/tauri.release.conf.json (bundle.windows.nsis.installerHooks).

!macro NSIS_HOOK_POSTINSTALL
  ; Open in RepoTailor (D-2): URL protocol, folder and folder-background context menu.
  WriteRegStr HKCU "Software\Classes\repotailor" "" "URL:RepoTailor"
  WriteRegStr HKCU "Software\Classes\repotailor" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\repotailor\DefaultIcon" "" "$INSTDIR\${MAINBINARYNAME}.exe,0"
  WriteRegStr HKCU "Software\Classes\repotailor\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'
  WriteRegStr HKCU "Software\Classes\Directory\shell\RepoTailor" "" "Open in RepoTailor"
  WriteRegStr HKCU "Software\Classes\Directory\shell\RepoTailor" "Icon" "$INSTDIR\${MAINBINARYNAME}.exe,0"
  WriteRegStr HKCU "Software\Classes\Directory\shell\RepoTailor\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'
  WriteRegStr HKCU "Software\Classes\Directory\Background\shell\RepoTailor" "" "Open in RepoTailor"
  WriteRegStr HKCU "Software\Classes\Directory\Background\shell\RepoTailor" "Icon" "$INSTDIR\${MAINBINARYNAME}.exe,0"
  WriteRegStr HKCU "Software\Classes\Directory\Background\shell\RepoTailor\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%V"'
  Push $0
  Push $1
  Push $2
  Push $3
  Push $4
  Push $5
  Push $6
  ReadRegStr $0 HKCU "Environment" "Path"
  StrCpy $1 ";$0;"
  StrCpy $2 ";$INSTDIR;"
  StrLen $3 $2
  StrLen $4 $1
  StrCpy $5 0
  rpt_path_add_loop:
    IntOp $6 $5 + $3
    IntCmp $6 $4 +1 +1 rpt_path_add_append
    StrCpy $6 $1 $3 $5
    StrCmp $6 $2 rpt_path_add_done
    IntOp $5 $5 + 1
    Goto rpt_path_add_loop
  rpt_path_add_append:
    StrCmp $0 "" 0 +3
      StrCpy $0 "$INSTDIR"
      Goto +2
    StrCpy $0 "$0;$INSTDIR"
    WriteRegExpandStr HKCU "Environment" "Path" "$0"
    SendMessage 0xFFFF 0x1A 0 "STR:Environment" /TIMEOUT=5000
  rpt_path_add_done:
  Pop $6
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  DeleteRegKey HKCU "Software\Classes\repotailor"
  DeleteRegKey HKCU "Software\Classes\Directory\shell\RepoTailor"
  DeleteRegKey HKCU "Software\Classes\Directory\Background\shell\RepoTailor"
  Push $0
  Push $1
  Push $2
  Push $3
  Push $4
  Push $5
  Push $6
  Push $7
  ReadRegStr $0 HKCU "Environment" "Path"
  StrCpy $1 ";$0;"
  StrCpy $2 ";$INSTDIR;"
  StrLen $3 $2
  StrLen $4 $1
  StrCpy $5 0
  rpt_path_rm_loop:
    IntOp $6 $5 + $3
    IntCmp $6 $4 +1 +1 rpt_path_rm_done
    StrCpy $6 $1 $3 $5
    StrCmp $6 $2 rpt_path_rm_found
    IntOp $5 $5 + 1
    Goto rpt_path_rm_loop
  rpt_path_rm_found:
    ; before the match + one ";" + after the match, then strip the wrapping ";" on both ends
    StrCpy $6 $1 $5
    IntOp $7 $5 + $3
    StrCpy $7 $1 "" $7
    StrCpy $0 "$6;$7"
    StrCpy $0 $0 "" 1
    StrCpy $0 $0 -1
    WriteRegExpandStr HKCU "Environment" "Path" "$0"
    SendMessage 0xFFFF 0x1A 0 "STR:Environment" /TIMEOUT=5000
  rpt_path_rm_done:
  Pop $7
  Pop $6
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
!macroend
