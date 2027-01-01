; De launcher kan zonder venster doorwerken, na een opdracht van een AI of een script. Dat draait
; als launcher-cli.exe, en Windows vervangt of verwijdert geen programma dat draait: een stille setup
; sloeg het dan over, en zei toch dat alles gelukt was.
!macro STOP_IN_BACKGROUND
  ${If} ${FileExists} "$INSTDIR\launcher-cli.exe"
    Push $0
    Push $1
    ; Zonder consolevenster. Een oudere versie kent deze opdracht niet en stopt meteen.
    nsExec::Exec /TIMEOUT=20000 '"$INSTDIR\launcher-cli.exe" headless --stop'
    Pop $0
    ; Gestopt is nog niet weg: wacht tot er in het bestand geschreven mag worden.
    StrCpy $1 0
    ${Do}
      ClearErrors
      FileOpen $0 "$INSTDIR\launcher-cli.exe" a
      ${IfNot} ${Errors}
        FileClose $0
        ${ExitDo}
      ${EndIf}
      Sleep 100
      IntOp $1 $1 + 1
    ${LoopUntil} $1 >= 50
    ClearErrors
    Pop $1
    Pop $0
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro STOP_IN_BACKGROUND
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro STOP_IN_BACKGROUND
!macroend
