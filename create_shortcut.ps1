# Cria um atalho do Auralis (Rust + Tauri v2) na Area de Trabalho com o icone proprio
$exe = 'C:\Users\Administrator\Music\jbl-portable-rs\target\release\auralis.exe'
$icon = 'C:\Users\Administrator\Music\jbl-portable-rs\crates\jbl-desktop\icons\icon.ico'

if (-not (Test-Path $exe)) {
    Write-Error "Executavel nao encontrado em $exe. Rode 'cargo build --release' primeiro."
    exit 1
}

$desktop = [Environment]::GetFolderPath('Desktop')
$lnkPath = Join-Path $desktop 'Auralis.lnk'
$ws = New-Object -ComObject WScript.Shell
$sc = $ws.CreateShortcut($lnkPath)
$sc.TargetPath = $exe
$sc.WorkingDirectory = Split-Path $exe
$sc.IconLocation = $icon
$sc.Description = 'Auralis — Controle Acustico Bluetooth Nativo para Windows'
$sc.Save()
Write-Host "Atalho criado em: $lnkPath"
