# Compile Prisme, l'installe pour l'utilisateur courant (sans droits admin) et crée le raccourci du menu Démarrer.
# .\install.ps1 -Desinstaller pour tout retirer (la configuration dans %APPDATA%\Prisme est conservée).
param([switch]$Desinstaller)
$ErrorActionPreference = 'Stop'
$dst = Join-Path $env:LOCALAPPDATA 'Programs\Prisme'
$lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'Prisme.lnk'
if (-not $Desinstaller) {
    cargo build --release --bins --manifest-path (Join-Path $PSScriptRoot 'Cargo.toml')
    if ($LASTEXITCODE) { throw 'La compilation a échoué.' }
}
Get-Process prisme-ui -ErrorAction SilentlyContinue | ForEach-Object { [void]$_.CloseMainWindow() }
if (Test-Path "$dst\prisme.exe") { & "$dst\prisme.exe" --quit }
for ($i = 0; $i -lt 50 -and (Get-Process prisme, prisme-ui, prisme-ecrans -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 100 }
if ($Desinstaller) {
    foreach ($f in 'prisme.exe', 'prisme-ui.exe', 'prisme-ecrans.exe', 'prisme-probe.exe') { Remove-Item "$dst\$f" -ErrorAction SilentlyContinue }
    Remove-Item (Join-Path $env:LOCALAPPDATA 'Prisme\openrgb') -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item $lnk -ErrorAction SilentlyContinue
    Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name Prisme -ErrorAction SilentlyContinue
    'Prisme est désinstallé.'
    return
}
New-Item -ItemType Directory -Force $dst | Out-Null
foreach ($f in 'prisme.exe', 'prisme-ui.exe', 'prisme-ecrans.exe', 'prisme-probe.exe') { Copy-Item (Join-Path $PSScriptRoot "target\release\$f") $dst -Force }
$s = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk)
$s.TargetPath = "$dst\prisme.exe"
$s.WorkingDirectory = $dst
$s.Save()
Start-Process "$dst\prisme.exe"
"Prisme est installé dans $dst"
