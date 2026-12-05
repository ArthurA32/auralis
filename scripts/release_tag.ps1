<#
.SYNOPSIS
    Sistema de upgrade unificado no padrão exato do Arduino Turbo IDE:
    - Odômetro decimal de 3 casas + Build sequencial em version.json (sincronizado com Cargo.toml e tauri.conf.json)
    - Compila Auralis.exe + Instalador NSIS (Auralis_Setup_x64.exe com /UPDATE /AUTO_RESTART) + SHA-256
    - Faz commit, cria tag vX.Y.Z, envia ao GitHub e publica a Release automaticamente!

.EXAMPLE
    .\scripts\release_tag.ps1
    .\scripts\release_tag.ps1 -Changelog "Nova função X|Correção Y"
    .\scripts\release_tag.ps1 -Version 1.2.0
#>
param(
    [string]$Version = "",
    [string]$Changelog = "",
    [switch]$CloudOnly
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$versionJsonPath = Join-Path $root "version.json"
$cargoPath = Join-Path $root "Cargo.toml"
$tauriPath = Join-Path $root "crates\jbl-desktop\tauri.conf.json"

$vData = Get-Content $versionJsonPath -Raw | ConvertFrom-Json
$current = [string]$vData.x64.version
$parts = $current.Split('.')
$maj = [int]$parts[0]; $min = [int]$parts[1]; $pat = [int]$parts[2]

if ([string]::IsNullOrWhiteSpace($Version)) {
    # Regra do Odômetro Decimal de 3 casas (idêntica a scripts/bump-version.js do Arduino Turbo IDE)
    $pat++
    if ($pat -gt 9) {
        $pat = 0
        $min++
        if ($min -gt 9) {
            $min = 0
            $maj++
        }
    }
    $Version = "$maj.$min.$pat"
} else {
    $Version = $Version.TrimStart('v', 'V')
    if ($Version -notmatch '^\d+\.\d+\.\d+$') {
        throw "Versão inválida '$Version'. Use o formato X.Y.Z"
    }
}

$nextBuild = ([int]$vData.x64.build) + 1
$today = (Get-Date).ToString("yyyy-MM-dd")
$tag = "v$Version"

Write-Host "=== Odômetro Auralis: v$current -> $tag (Build #$nextBuild) ===" -ForegroundColor Cyan

# Resolve token GitHub (env GITHUB_TOKEN ou gh CLI)
$tok = $env:GITHUB_TOKEN
if ([string]::IsNullOrWhiteSpace($tok) -and (Get-Command gh -ErrorAction SilentlyContinue)) {
    $tok = (gh auth token 2>$null)
}
if ([string]::IsNullOrWhiteSpace($tok)) {
    throw "Defina `$env:GITHUB_TOKEN ou autentique 'gh auth login' antes de publicar."
}

# 1) Atualiza version.json, Cargo.toml e tauri.conf.json em sincronia estrita
$vData.x64.version = $Version
$vData.x64.build = $nextBuild
$vData.x64.releaseDate = $today
if (-not [string]::IsNullOrWhiteSpace($Changelog)) {
    $vData.x64.changelog = @($Changelog.Split('|') | ForEach-Object { $_.Trim() } | Where-Object { $_ })
}
$vData | ConvertTo-Json -Depth 5 | Set-Content -Path $versionJsonPath -Encoding utf8

$cargoContent = Get-Content $cargoPath -Raw
$newCargo = [regex]::Replace($cargoContent, '(?m)^(version\s*=\s*")\d+\.\d+\.\d+(")', "`${1}$Version`${2}", 1)
Set-Content -Path $cargoPath -Value $newCargo -NoNewline -Encoding utf8

$tauriContent = Get-Content $tauriPath -Raw
$newTauri = [regex]::Replace($tauriContent, '("version"\s*:\s*")\d+\.\d+\.\d+(")', "`${1}$Version`${2}", 1)
Set-Content -Path $tauriPath -Value $newTauri -NoNewline -Encoding utf8

# 2) Testa e compila release + instalador NSIS (/UPDATE /AUTO_RESTART)
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo test --workspace
if ($LASTEXITCODE -ne 0) { throw "Testes falharam! Release abortada." }

if (-not $CloudOnly) {
    cargo build --release -p jbl-desktop
    if ($LASTEXITCODE -ne 0) { throw "Build release falhou!" }
}

git add version.json Cargo.toml Cargo.lock crates/jbl-desktop/tauri.conf.json
git commit -m "chore: release $tag (Build #$nextBuild)"
git tag -a $tag -m "Auralis $tag (Build #$nextBuild)"

$basic = [Convert]::ToBase64String([Text.Encoding]::ASCII.GetBytes("ArthurA32:${tok}"))
git -c "http.extraHeader=Authorization: Basic $basic" push origin main
if ($LASTEXITCODE -ne 0) { throw "Falha ao enviar branch main" }
git -c "http.extraHeader=Authorization: Basic $basic" push origin $tag
if ($LASTEXITCODE -ne 0) { throw "Falha ao enviar tag $tag" }

if ($CloudOnly) {
    Write-Host "Tag $tag enviada para build na nuvem." -ForegroundColor Green
    exit 0
}

# 3) Gera dist/Auralis.exe + dist/Auralis_Setup_x64.exe + SHA-256
New-Item -ItemType Directory -Force -Path "dist" | Out-Null
Copy-Item "target\release\auralis.exe" "dist\Auralis.exe" -Force

$makensis = "C:\Program Files (x86)\NSIS\makensis.exe"
if (-not (Test-Path $makensis)) { throw "NSIS não encontrado em $makensis" }
& $makensis "/DAPP_VERSION=$Version" "/DOUTPUT_FILE=..\dist\Auralis_Setup_x64.exe" "installer\auralis.nsi"
if ($LASTEXITCODE -ne 0) { throw "Falha ao compilar instalador NSIS!" }

$setupSha = (Get-FileHash "dist\Auralis_Setup_x64.exe" -Algorithm SHA256).Hash.ToLowerInvariant()
"$setupSha  Auralis_Setup_x64.exe" | Set-Content -Path "dist\Auralis_Setup_x64.exe.sha256" -NoNewline -Encoding ascii

$exeSha = (Get-FileHash "dist\Auralis.exe" -Algorithm SHA256).Hash.ToLowerInvariant()
"$exeSha  Auralis.exe" | Set-Content -Path "dist\Auralis.exe.sha256" -NoNewline -Encoding ascii

# 4) Publica GitHub Release com instalador canônico Auralis_Setup_x64.exe + SHA-256
$clLines = ($vData.x64.changelog | ForEach-Object { "- $_" }) -join "`n"
$headers = @{
    Authorization = "Bearer $tok"
    Accept        = "application/vnd.github+json"
    "User-Agent"  = "Auralis-Publisher/$Version"
}

$relBody = @{
    tag_name   = $tag
    name       = "Auralis $tag (Build #$nextBuild)"
    body       = "## Auralis $tag (Build #$nextBuild)`n`n$clLines`n`n### Integridade SHA-256`n- ``Auralis_Setup_x64.exe``: ``$setupSha```n- ``Auralis.exe``: ``$exeSha``"
    draft      = $false
    prerelease = $false
} | ConvertTo-Json -Depth 4

$rel = Invoke-RestMethod -Method Post -Uri "https://api.github.com/repos/ArthurA32/auralis/releases" -Headers $headers -Body $relBody -ContentType "application/json; charset=utf-8"
$uploadBase = ($rel.upload_url -replace '\{\?name,label\}$', '')

foreach ($asset in @("Auralis_Setup_x64.exe", "Auralis_Setup_x64.exe.sha256", "Auralis.exe", "Auralis.exe.sha256")) {
    $filePath = Join-Path $root "dist\$asset"
    $ctype = if ($asset.EndsWith(".exe")) { "application/octet-stream" } else { "text/plain" }
    Invoke-RestMethod -Method Post -Uri "${uploadBase}?name=$asset" -Headers $headers -InFile $filePath -ContentType $ctype | Out-Null
    Write-Host "Asset enviado: $asset" -ForegroundColor Green
}

Write-Host "`nRelease publicada: $($rel.html_url)" -ForegroundColor Yellow
