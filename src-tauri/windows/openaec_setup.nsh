; Copied from OpenAEC-Blueprint kit/shared/tauri by scripts/sync-openaec.mjs; do not edit here.
; The setup for Windows stops the program without a window first, and moves it aside when it is still in use. It may run
; after a command of an assistant or a script, or for as long as an assistant is connected, and Windows does not replace or
; delete a program that runs: a silent setup left the old one, and said that all went well. The launcher stops it itself,
; but somebody may also start the setup or the uninstaller by hand.
;
; In src-tauri/tauri.conf.json:
;
;     "bundle": { "windows": { "nsis": { "installerHooks": "windows/openaec_setup.nsh" } } }
;
; An app with hooks of its own keeps its own file there, with this as the last line of it (the path is from that file, here
; for one in a folder of src-tauri):
;
;     !include "${__FILEDIR__}\..\windows\openaec_setup.nsh"
;
; and `!insertmacro OPENAEC_STOP_SERVER` at the start of its own NSIS_HOOK_PREINSTALL and NSIS_HOOK_PREUNINSTALL. The one it
; has not, comes from here.

!include LogicLib.nsh

!macro OPENAEC_STOP_SERVER
  ${If} ${FileExists} "$INSTDIR\launcher-cli.exe"
    Push $0
    Push $1
    ; Without a console. An older version does not know this command, and stops at once.
    nsExec::Exec /TIMEOUT=20000 '"$INSTDIR\launcher-cli.exe" headless --stop'
    Pop $0
    ; It may still be in use: it is stopping, or an assistant is connected to it (`mcp`), which goes on with the old version
    ; until it starts again. Windows does not overwrite a program that runs, but does rename it. Always, and not only when
    ; it is in use: while a virus scanner looks at it, it opens for writing and still cannot be replaced. Not inside
    ; $INSTDIR, which would then stay after removing the app, and not with /REBOOTOK, which makes the setup ask for a
    ; restart of the computer.
    ${For} $1 1 99
      ClearErrors
      Rename "$INSTDIR\launcher-cli.exe" "$TEMP\launcher-cli-old-$1.exe"
      ${IfNot} ${Errors}
        ; A copy that nobody runs, for when somebody cancels the setup after this: the app is then still whole.
        CopyFiles /SILENT "$TEMP\launcher-cli-old-$1.exe" "$INSTDIR\launcher-cli.exe"
        ${ExitFor}
      ${EndIf}
    ${Next}
    Pop $1
    Pop $0
  ${EndIf}
  ; What was moved aside, now or by an earlier setup, and does not run any more.
  Delete "$TEMP\launcher-cli-old-*.exe"
  ClearErrors
!macroend

!ifmacrondef NSIS_HOOK_PREINSTALL
  !macro NSIS_HOOK_PREINSTALL
    !insertmacro OPENAEC_STOP_SERVER
  !macroend
!endif

!ifmacrondef NSIS_HOOK_PREUNINSTALL
  !macro NSIS_HOOK_PREUNINSTALL
    !insertmacro OPENAEC_STOP_SERVER
  !macroend
!endif
