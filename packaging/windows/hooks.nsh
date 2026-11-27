; SPDX-License-Identifier: Apache-2.0
; Copyright 2026 The GitTailor Authors
;
; NSIS hooks of the GitTailor installer (wave 4, strand H): put the install folder, which holds
; `gittailor.exe`, on the PATH of the current user (HKCU\Environment, no administrator needed) and
; take it off again when uninstalling. Plain NSIS, no plugin: ";<dir>;" is searched in ";<PATH>;".
; Referenced by apps/desktop/src-tauri/tauri.release.conf.json (bundle.windows.nsis.installerHooks).

!macro NSIS_HOOK_POSTINSTALL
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
  gt_path_add_loop:
    IntOp $6 $5 + $3
    IntCmp $6 $4 +1 +1 gt_path_add_append
    StrCpy $6 $1 $3 $5
    StrCmp $6 $2 gt_path_add_done
    IntOp $5 $5 + 1
    Goto gt_path_add_loop
  gt_path_add_append:
    StrCmp $0 "" 0 +3
      StrCpy $0 "$INSTDIR"
      Goto +2
    StrCpy $0 "$0;$INSTDIR"
    WriteRegExpandStr HKCU "Environment" "Path" "$0"
    SendMessage 0xFFFF 0x1A 0 "STR:Environment" /TIMEOUT=5000
  gt_path_add_done:
  Pop $6
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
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
  gt_path_rm_loop:
    IntOp $6 $5 + $3
    IntCmp $6 $4 +1 +1 gt_path_rm_done
    StrCpy $6 $1 $3 $5
    StrCmp $6 $2 gt_path_rm_found
    IntOp $5 $5 + 1
    Goto gt_path_rm_loop
  gt_path_rm_found:
    ; before the match + one ";" + after the match, then strip the wrapping ";" on both ends
    StrCpy $6 $1 $5
    IntOp $7 $5 + $3
    StrCpy $7 $1 "" $7
    StrCpy $0 "$6;$7"
    StrCpy $0 $0 "" 1
    StrCpy $0 $0 -1
    WriteRegExpandStr HKCU "Environment" "Path" "$0"
    SendMessage 0xFFFF 0x1A 0 "STR:Environment" /TIMEOUT=5000
  gt_path_rm_done:
  Pop $7
  Pop $6
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
!macroend
