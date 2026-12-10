# Lance une commande cargo en arrière-plan ; sortie dans build.out / build.err, fin dans build.done.
param([string]$CargoArgs = 'check --tests')
$r = $PSScriptRoot
Remove-Item "$r\build.done" -ErrorAction SilentlyContinue
Start-Process -FilePath "$env:USERPROFILE\.cargo\bin\cargo.exe" -ArgumentList "$CargoArgs --color never" -WorkingDirectory "$r\src-tauri" -RedirectStandardOutput "$r\build.out" -RedirectStandardError "$r\build.err" -WindowStyle Hidden
