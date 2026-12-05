<#
.SYNOPSIS
    Sobe a versão do Auralis (odômetro decimal), roda testes, compila release,
    gera SHA-256, faz commit + tag vX.Y.Z, envia ao GitHub e publica a Release
    com Auralis.exe + Auralis.exe.sha256 (para o Auto-Updater detectar imediatamente).

.EXAMPLE
    .\scripts\release_tag.ps1                  # Incrementa patch (1.0.0 -> 1.0.1) e publica Release
    .\scripts\release_tag.ps1 -Version 1.1.0   # Define versão exata e publica Release
    .\scripts\release_tag.ps1 -CloudOnly       # Só sobe commit + tag (para build via GitHub Actions)
#>
param(
    [string]$Version = "",
    [switch]$CloudOnly,
    [string]$Notes = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$cargoPath = Join-Path $root "Cargo.toml"
$tauriPath = Join-Path $root "crates\jbl-desktop\tauri.conf.json"

$cargoContent = Get-Content $cargoPath -Raw
if ($cargoContent -notmatch 'version\s*=\s*"(\d+)\.(\d+)\.(\d+)"') {
    throw "Não foi possível ler a versão atual em Cargo.toml"
}

$maj = [int]$Matches[1]
$min = [int]$Matches[2]
$pat = [int]$Matches[3]
$current = "$maj.$min.$pat"

if ([string]::IsNullOrWhiteSpace($Version)) {
    $pat++
    if ($pat -ge 10) {
        $pat = 0
        $min++
        if ($min -ge 10) {
            $min = 0
            $maj++
        }
    }
    $Version = "$maj.$min.$pat"
} else {
    $Version = $Version.TrimStart('v', 'V')
    if ($Version -notmatch '^\d+\.\d+\.\d+$') {
        throw "Versão inválida '$Version'. Use o formato X.Y.Z (ex: 1.0.1)"
    }
}

$tag = "v$Version"
Write-Host "=== Publicando Auralis: v$current -> $tag ===" -ForegroundColor Cyan

# Resolve token GitHub (env GITHUB_TOKEN ou GitHub CLI 'gh auth token')
$tok = $env:GITHUB_TOKEN
if ([string]::IsNullOrWhiteSpace($tok) -and (Get-Command gh -ErrorAction SilentlyContinue)) {
    $tok = (gh auth token 2>$null)
}
if ([string]::IsNullOrWhiteSpace($tok)) {
    throw "Defina `$env:GITHUB_TOKEN ou autentique o GitHub CLI (gh auth login) antes de publicar."
}

# Atualiza Cargo.toml e tauri.conf.json
$newCargo = [regex]::Replace($cargoContent, '(?m)^(version\s*=\s*")\d+\.\d+\.\d+(")', "`${1}$Version`${2}", 1)
Set-Content -Path $cargoPath -Value $newCargo -NoNewline -Encoding utf8

$tauriContent = Get-Content $tauriPath -Raw
$newTauri = [regex]::Replace($tauriContent, '("version"\s*:\s*")\d+\.\d+\.\d+(")', "`${1}$Version`${2}", 1)
Set-Content -Path $tauriPath -Value $newTauri -NoNewline -Encoding utf8

# Testa e (se não -CloudOnly) compila release local
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo test --workspace
if ($LASTEXITCODE -ne 0) { throw "Testes falharam! Release abortada." }

if (-not $CloudOnly) {
    cargo build --release -p jbl-desktop
    if ($LASTEXITCODE -ne 0) { throw "Build release falhou!" }
}

git add Cargo.toml Cargo.lock crates/jbl-desktop/tauri.conf.json
git commit -m "chore: release $tag"
git tag -a $tag -m "Auralis $tag"

$basic = [Convert]::ToBase64String([Text.Encoding]::ASCII.GetBytes("ArthurA32:${tok}"))
git -c "http.extraHeader=Authorization: Basic $basic" push origin main
if ($LASTEXITCODE -ne 0) { throw "Falha ao enviar branch main" }
git -c "http.extraHeader=Authorization: Basic $basic" push origin $tag
if ($LASTEXITCODE -ne 0) { throw "Falha ao enviar tag $tag" }

if ($CloudOnly) {
    Write-Host "`nTag $tag enviada para build na nuvem (GitHub Actions)." -ForegroundColor Green
    exit 0
}

# Prepara dist/Auralis.exe + SHA-256 + Instalador NSIS (se instalado) e publica GitHub Release via REST API
New-Item -ItemType Directory -Force -Path "dist" | Out-Null
Copy-Item "target\release\auralis.exe" "dist\Auralis.exe" -Force
$sha = (Get-FileHash "dist\Auralis.exe" -Algorithm SHA256).Hash.ToLowerInvariant()
"$sha  Auralis.exe" | Set-Content -Path "dist\Auralis.exe.sha256" -NoNewline -Encoding ascii

$assetsToUpload = @("Auralis.exe", "Auralis.exe.sha256")
$makensis = "C:\Program Files (x86)\NSIS\makensis.exe"
if ((Test-Path $makensis) -and (Test-Path "installer\auralis.nsi")) {
    & $makensis "/DAPP_VERSION=$Version" "installer\auralis.nsi"
    if ($LASTEXITCODE -eq 0 -and (Test-Path "dist\Auralis_Setup_v${Version}_x64.exe")) {
        $assetsToUpload += "Auralis_Setup_v${Version}_x64.exe"
    }
}

$headers = @{
    Authorization = "Bearer $tok"
    Accept        = "application/vnd.github+json"
    "User-Agent"  = "Auralis-Publisher/$Version"
}

$relBody = @{
    tag_name               = $tag
    name                   = "Auralis $tag"
    body                   = $(if ($Notes) { $Notes } else { "Atualização Auralis $tag para Windows x64 (Instalador + Portátil).`n`nSHA-256 (``Auralis.exe``): ``$sha``" })
    draft                  = $false
    prerelease             = $false
    generate_release_notes = [string]::IsNullOrWhiteSpace($Notes)
} | ConvertTo-Json

$rel = Invoke-RestMethod -Method Post -Uri "https://api.github.com/repos/ArthurA32/auralis/releases" -Headers $headers -Body $relBody -ContentType "application/json"
$uploadBase = ($rel.upload_url -replace '\{\?name,label\}$', '')

foreach ($asset in $assetsToUpload) {
    $filePath = Join-Path $root "dist\$asset"
    $ctype = if ($asset.EndsWith(".exe")) { "application/octet-stream" } else { "text/plain" }
    $upHeaders = @{
        Authorization = "Bearer $tok"
        Accept        = "application/vnd.github+json"
        "User-Agent"  = "Auralis-Publisher/$Version"
    }
    Invoke-RestMethod -Method Post -Uri "${uploadBase}?name=$asset" -Headers $upHeaders -InFile $filePath -ContentType $ctype | Out-Null
    Write-Host "Asset enviado: $asset" -ForegroundColor Green
}

Write-Host "`nRelease publicada com sucesso: $($rel.html_url)" -ForegroundColor Yellow
Write-Host "Qualquer Auralis aberto já vai detectar a atualização $tag automaticamente!" -ForegroundColor Green
