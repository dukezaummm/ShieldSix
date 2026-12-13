; ShieldSix NSIS hooks (tauri.conf.json bundle.windows.nsis.installerHooks).
;
; The build lives in "$INSTDIR\game" (the launcher lays it out there from resources\larp\payload.zip
; on its first start, src-tauri\src\dist.rs). The Tauri uninstaller deletes only the files it
; installed and RMDir's without /r, so it leaves game\ alone. This hook deletes the build's own files,
; listed by the launcher in game\uninstall-files.txt (one relative path a line; a line ending in "\"
; is a folder, removed only when empty), and the shader pack. Saves (data), cache, logs, options.ini,
; game-dir.txt, the kit (DUKE-LARP-XESS) and the downloaded runtime DLLs stay, as do the launcher's
; settings (prefs.json, cofre, sessions) in $INSTDIR. On an update ($UpdateMode = 1) nothing is
; deleted: the new launcher swaps the build atomically on its next start.
; Model: VODKA cb3fe31 (uninstall-files list in the NSIS uninstaller), GPL-3.0-or-later.

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIf} ${FileExists} "$INSTDIR\game\uninstall-files.txt"
    ClearErrors
    FileOpen $R0 "$INSTDIR\game\uninstall-files.txt" r
    ${IfNot} ${Errors}
      ${Do}
        ClearErrors
        FileRead $R0 $R1
        ${If} ${Errors}
          ${ExitDo}
        ${EndIf}
        ; strip the line end (CR LF)
        ${Do}
          StrCpy $R2 $R1 1 -1
          ${If} $R2 == "$\r"
          ${OrIf} $R2 == "$\n"
            StrCpy $R1 $R1 -1
          ${Else}
            ${ExitDo}
          ${EndIf}
        ${Loop}
        ; only relative paths (the launcher writes them checked; this is a second guard)
        StrCpy $R2 $R1 1
        StrCpy $R3 $R1 1 1
        ${If} $R1 != ""
        ${AndIf} $R2 != "\"
        ${AndIf} $R2 != "."
        ${AndIf} $R3 != ":"
          StrCpy $R2 $R1 1 -1
          ${If} $R2 == "\"
            RMDir "$INSTDIR\game\$R1"
          ${Else}
            Delete "$INSTDIR\game\$R1"
          ${EndIf}
        ${EndIf}
      ${Loop}
      FileClose $R0
    ${EndIf}
    RMDir /r "$INSTDIR\game\bin\shader-replace"
    Delete "$INSTDIR\game\SHIELDSIX-PAYLOAD.json"
    Delete "$INSTDIR\game\uninstall-files.txt"
    RMDir "$INSTDIR\game\bin"
    RMDir "$INSTDIR\game"
    RMDir "$INSTDIR"
  ${EndIf}
!macroend
