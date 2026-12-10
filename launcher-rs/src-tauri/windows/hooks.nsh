; Hooks de l'installeur du nouveau launcher (Tauri).
;
; Avant l'installation : désinstalle l'ancien launcher Electron (2.x), qu'il soit installé
; pour l'utilisateur (AppData\Local\Programs) ou pour tous les utilisateurs (Program Files),
; sans toucher aux comptes ni aux fichiers du jeu (/KEEP_APP_DATA).
; Clés de registre et dossiers : ceux d'electron-builder pour appId « lunarcraftlauncher »
; et productName « LunarCraft-Launcher ».

!define LC_OLD_GUID "9451379e-2b69-5fbb-ba4b-1fb72548e3df"
!define LC_OLD_UNINSTALLER "Uninstall LunarCraft-Launcher.exe"
!define LC_OLD_DIRNAME "LunarCraft-Launcher"

; Désinstallation par utilisateur (pas besoin des droits administrateur).
!macro LC_REMOVE_OLD_USER DIR
  ${If} ${FileExists} "${DIR}\${LC_OLD_UNINSTALLER}"
    DetailPrint "Suppression de l'ancien launcher (${DIR})..."
    CopyFiles /SILENT "${DIR}\${LC_OLD_UNINSTALLER}" "$PLUGINSDIR\lc-old-uninstaller-user.exe"
    ExecWait '"$PLUGINSDIR\lc-old-uninstaller-user.exe" /S /KEEP_APP_DATA /currentuser _?=${DIR}' $R9
    RMDir /r "${DIR}"
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  Push $R7
  Push $R8
  Push $R9

  ; L'ancien launcher doit être fermé.
  nsExec::Exec 'taskkill /F /IM "LunarCraft-Launcher.exe"'
  Pop $R9
  Sleep 600

  ; 1. Installation pour l'utilisateur courant.
  ReadRegStr $R8 HKCU "Software\${LC_OLD_GUID}" InstallLocation
  ${If} $R8 != ""
    !insertmacro LC_REMOVE_OLD_USER "$R8"
  ${EndIf}
  !insertmacro LC_REMOVE_OLD_USER "$LOCALAPPDATA\Programs\${LC_OLD_DIRNAME}"
  !insertmacro LC_REMOVE_OLD_USER "$LOCALAPPDATA\Programs\lunarcraftlauncher"
  DeleteRegKey HKCU "Software\${LC_OLD_GUID}"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${LC_OLD_GUID}"

  ; 2. Installation pour tous les utilisateurs (Program Files) : demande les droits administrateur.
  SetRegView 64
  ReadRegStr $R8 HKLM "Software\${LC_OLD_GUID}" InstallLocation
  ${If} $R8 == ""
    SetRegView 32
    ReadRegStr $R8 HKLM "Software\${LC_OLD_GUID}" InstallLocation
  ${EndIf}
  SetRegView 64
  ${If} $R8 == ""
    StrCpy $R8 "$PROGRAMFILES64\${LC_OLD_DIRNAME}"
  ${EndIf}
  ${IfNot} ${FileExists} "$R8\${LC_OLD_UNINSTALLER}"
    StrCpy $R8 "$PROGRAMFILES32\${LC_OLD_DIRNAME}"
  ${EndIf}
  ${If} ${FileExists} "$R8\${LC_OLD_UNINSTALLER}"
    DetailPrint "Suppression de l'ancien launcher ($R8)..."
    CopyFiles /SILENT "$R8\${LC_OLD_UNINSTALLER}" "$PLUGINSDIR\lc-old-uninstaller-machine.exe"
    ; L'ancien launcher était installé pour tous les utilisateurs : Windows demande l'autorisation.
    ExecShellWait "runas" "$PLUGINSDIR\lc-old-uninstaller-machine.exe" '/S /KEEP_APP_DATA /allusers _?=$R8' SW_HIDE
    ${If} ${FileExists} "$R8\${LC_OLD_UNINSTALLER}"
      DetailPrint "L'ancien launcher n'a pas pu être désinstallé (autorisation refusée ?)."
    ${EndIf}
  ${EndIf}

  ; Raccourcis de l'ancien launcher (nom avec un tiret).
  Delete "$DESKTOP\LunarCraft-Launcher.lnk"
  Delete "$SMPROGRAMS\LunarCraft-Launcher.lnk"

  Pop $R9
  Pop $R8
  Pop $R7
!macroend
