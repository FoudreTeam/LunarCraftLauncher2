; Hooks de l'installeur du nouveau launcher (Tauri).
;
; Avant l'installation : désinstalle l'ancien launcher Electron (2.x) s'il est présent,
; sans toucher aux comptes ni aux fichiers du jeu (/KEEP_APP_DATA).
; La clé de registre est celle créée par electron-builder pour appId « lunarcraftlauncher ».

!define LC_OLD_GUID "9451379e-2b69-5fbb-ba4b-1fb72548e3df"
!define LC_OLD_UNINSTALLER "Uninstall LunarCraft-Launcher.exe"

!macro NSIS_HOOK_PREINSTALL
  Push $R8
  Push $R9
  ReadRegStr $R8 HKCU "Software\${LC_OLD_GUID}" InstallLocation
  ${If} $R8 == ""
    StrCpy $R8 "$LOCALAPPDATA\Programs\lunarcraftlauncher"
  ${EndIf}
  ${If} ${FileExists} "$R8\${LC_OLD_UNINSTALLER}"
    DetailPrint "Remplacement de l'ancien launcher LunarCraft..."
    nsExec::Exec 'taskkill /F /IM "LunarCraft-Launcher.exe"'
    Pop $R9
    Sleep 500
    CopyFiles /SILENT "$R8\${LC_OLD_UNINSTALLER}" "$PLUGINSDIR\lc-old-uninstaller.exe"
    ExecWait '"$PLUGINSDIR\lc-old-uninstaller.exe" /S /KEEP_APP_DATA /currentuser _?=$R8' $R9
    RMDir /r "$R8"
    DeleteRegKey HKCU "Software\${LC_OLD_GUID}"
    DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${LC_OLD_GUID}"
    Delete "$DESKTOP\LunarCraft-Launcher.lnk"
    Delete "$SMPROGRAMS\LunarCraft-Launcher.lnk"
  ${EndIf}
  Pop $R9
  Pop $R8
!macroend
