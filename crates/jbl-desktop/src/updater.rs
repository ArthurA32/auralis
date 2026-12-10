//! Auto-Updater nativo em Rust seguindo exatamente o modelo do Arduino Turbo IDE:
//! 1. Versão + Build embutidos via `version.json` (regra do odômetro decimal de 3 casas).
//! 2. Consulta `GET /repos/ArthurA32/auralis/releases/latest` com fallback automático sem cota
//!    via redirect web (`github.com/ArthurA32/auralis/releases/latest` -> 302) para nunca dar HTTP 403 em CGNAT.
//! 3. Baixa o instalador universal oficial comprimido (`Auralis_Setup_Universal.exe`, x64 + ARM64)
//!    para `%TEMP%` com streaming de progresso (MB + %) e validação criptográfica SHA-256.
//! 4. Ao clicar em "Instalar e Reiniciar Agora", dispara o instalador com `/UPDATE /AUTO_RESTART`
//!    (pulando todas as telas do wizard, autodetectando x64 vs ARM64, fechando o app silenciosamente
//!    sem janela CMD e reabrindo atualizado na arquitetura nativa!).

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const GITHUB_OWNER: &str = "ArthurA32";
pub const GITHUB_REPO: &str = "auralis";
pub const INSTALLER_ASSET_NAME: &str = "Auralis_Setup_Universal.exe";
pub const INSTALLER_SHA_ASSET_NAME: &str = "Auralis_Setup_Universal.exe.sha256";
pub const LEGACY_INSTALLER_ASSET_NAME: &str = "Auralis_Setup_x64.exe";
const VERSION_JSON_RAW: &str = include_str!("../../../version.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppVersionInfo {
    pub version: String,
    pub build: u32,
    pub target: String,
    pub release_date: String,
}

#[derive(Debug, Deserialize)]
struct VersionFile {
    x64: VersionArchEntry,
    #[serde(default)]
    arm64: Option<VersionArchEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VersionArchEntry {
    version: String,
    build: u32,
    target: String,
    release_date: String,
}

pub fn get_app_version_info() -> AppVersionInfo {
    if let Ok(vf) = serde_json::from_str::<VersionFile>(VERSION_JSON_RAW) {
        #[cfg(target_arch = "aarch64")]
        let entry = vf.arm64.unwrap_or(vf.x64);
        #[cfg(not(target_arch = "aarch64"))]
        let entry = vf.x64;

        return AppVersionInfo {
            version: entry.version,
            build: entry.build,
            target: entry.target,
            release_date: entry.release_date,
        };
    }
    #[cfg(target_arch = "aarch64")]
    let fallback_target = "Windows ARM64 Nativo";
    #[cfg(not(target_arch = "aarch64"))]
    let fallback_target = "Windows x64 Nativo";

    AppVersionInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        build: 1,
        target: fallback_target.to_string(),
        release_date: String::new(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub current_build: u32,
    pub latest_version: String,
    pub tag_name: String,
    pub update_available: bool,
    pub release_notes: String,
    pub html_url: String,
    pub installer_name: Option<String>,
    pub download_url: Option<String>,
    pub sha256_url: Option<String>,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgressEvent {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: u8,
    pub stage: String, // "downloading" | "verifying" | "ready"
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

fn build_http_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    let ver = get_app_version_info().version;
    reqwest::Client::builder()
        .user_agent(format!("Auralis/{ver}"))
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| format!("Falha ao inicializar cliente HTTP: {e}"))
}

pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let main = clean.split(['-', '+']).next().unwrap_or(clean);
    let mut parts = main.split('.');
    let maj = parts.next()?.parse::<u64>().ok()?;
    let min = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let pat = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((maj, min, pat))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

pub fn parse_sha256_text(text: &str) -> Option<String> {
    let token = text
        .split_whitespace()
        .find(|t| t.len() == 64 && t.chars().all(|c| c.is_ascii_hexdigit()))?;
    Some(token.to_ascii_lowercase())
}

pub fn extract_tag_from_release_url(url: &str) -> Option<String> {
    let marker = "/releases/tag/";
    let idx = url.find(marker)?;
    let tail = &url[idx + marker.len()..];
    let tag = tail.split(['?', '#', '/']).next()?.trim();
    if tag.is_empty() {
        None
    } else {
        Some(tag.to_string())
    }
}

/// Remove instaladores temporários antigos em `%TEMP%` (`Auralis_Update_*.exe`) e restos `.old`.
pub fn cleanup_old_binary() {
    if let Ok(cur) = std::env::current_exe() {
        if let Some(fname) = cur.file_name() {
            let mut old_name = fname.to_os_string();
            old_name.push(".old");
            let old = cur.with_file_name(old_name);
            if old.exists() {
                let _ = std::fs::remove_file(&old);
            }
        }
    }
    if let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("Auralis_Update_") && name.ends_with(".exe") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// Fallback sem limite de API (`github.com/.../releases/latest` -> redirect `302` -> `/releases/tag/vX.Y.Z`).
async fn check_latest_via_web_redirect(cur: &AppVersionInfo) -> Result<UpdateCheckResult, String> {
    let web_url = format!("https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/latest");
    let no_redir = reqwest::Client::builder()
        .user_agent(format!("Auralis/{}", cur.version))
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("Falha HTTP (redirect): {e}"))?;

    let resp = no_redir
        .get(&web_url)
        .send()
        .await
        .map_err(|e| format!("Sem conexão com github.com: {e}"))?;

    let location = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    let Some(loc) = location else {
        return Ok(UpdateCheckResult {
            current_version: cur.version.clone(),
            current_build: cur.build,
            latest_version: cur.version.clone(),
            tag_name: format!("v{}", cur.version),
            update_available: false,
            release_notes: String::new(),
            html_url: format!("https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases"),
            installer_name: None,
            download_url: None,
            sha256_url: None,
            size_bytes: None,
        });
    };

    let Some(tag) = extract_tag_from_release_url(&loc) else {
        return Ok(UpdateCheckResult {
            current_version: cur.version.clone(),
            current_build: cur.build,
            latest_version: cur.version.clone(),
            tag_name: format!("v{}", cur.version),
            update_available: false,
            release_notes: String::new(),
            html_url: loc,
            installer_name: None,
            download_url: None,
            sha256_url: None,
            size_bytes: None,
        });
    };

    let latest_ver = tag.trim_start_matches(['v', 'V']).to_string();
    let mut chosen_name = INSTALLER_ASSET_NAME;
    let mut setup_url = format!(
        "https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/download/{tag}/{INSTALLER_ASSET_NAME}"
    );
    let mut sha_url = format!(
        "https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/download/{tag}/{INSTALLER_SHA_ASSET_NAME}"
    );

    let newer = is_newer_version(&cur.version, &latest_ver);
    let mut size_bytes = None;
    let mut installer_exists = true;

    if newer {
        if let Ok(client) = build_http_client(12) {
            if let Ok(head) = client.head(&setup_url).send().await {
                if head.status().is_success() {
                    installer_exists = true;
                    size_bytes = head.content_length();
                } else {
                    // Fallback para releases legadas que tinham apenas Auralis_Setup_x64.exe
                    let legacy_url = format!(
                        "https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/download/{tag}/{LEGACY_INSTALLER_ASSET_NAME}"
                    );
                    if let Ok(head2) = client.head(&legacy_url).send().await {
                        installer_exists = head2.status().is_success();
                        if installer_exists {
                            chosen_name = LEGACY_INSTALLER_ASSET_NAME;
                            setup_url = legacy_url;
                            sha_url = format!("{setup_url}.sha256");
                            size_bytes = head2.content_length();
                        }
                    } else {
                        installer_exists = false;
                    }
                }
            }
        }
    }

    Ok(UpdateCheckResult {
        current_version: cur.version.clone(),
        current_build: cur.build,
        latest_version: latest_ver,
        tag_name: tag.clone(),
        update_available: newer && installer_exists,
        release_notes: format!(
            "Nova versão {tag} disponível no GitHub Releases.\n\nO instalador oficial ({chosen_name}) será baixado e aplicado automaticamente no modo /UPDATE /AUTO_RESTART."
        ),
        html_url: loc,
        installer_name: Some(chosen_name.to_string()),
        download_url: if installer_exists { Some(setup_url) } else { None },
        sha256_url: if installer_exists { Some(sha_url) } else { None },
        size_bytes,
    })
}

/// Consulta a última release no GitHub (API REST + fallback web redirect sem HTTP 403),
/// priorizando o instalador oficial `Auralis_Setup_x64.exe` igual ao Arduino Turbo IDE.
pub async fn check_latest_release() -> Result<UpdateCheckResult, String> {
    let cur = get_app_version_info();
    let url = format!(
        "https://api.github.com/repos/{GITHUB_OWNER}/{GITHUB_REPO}/releases/latest"
    );
    let client = build_http_client(12)?;
    let resp = match client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => return check_latest_via_web_redirect(&cur).await,
    };

    let status = resp.status().as_u16();
    if status == 403 || status == 429 {
        return check_latest_via_web_redirect(&cur).await;
    }

    if status == 404 {
        return Ok(UpdateCheckResult {
            current_version: cur.version.clone(),
            current_build: cur.build,
            latest_version: cur.version.clone(),
            tag_name: format!("v{}", cur.version),
            update_available: false,
            release_notes: String::new(),
            html_url: format!("https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases"),
            installer_name: None,
            download_url: None,
            sha256_url: None,
            size_bytes: None,
        });
    }

    if !resp.status().is_success() {
        return check_latest_via_web_redirect(&cur).await;
    }

    let release: GithubRelease = resp
        .json()
        .await
        .map_err(|e| format!("Falha ao interpretar release do GitHub: {e}"))?;

    if release.draft || release.prerelease {
        return Ok(UpdateCheckResult {
            current_version: cur.version.clone(),
            current_build: cur.build,
            latest_version: cur.version.clone(),
            tag_name: release.tag_name,
            update_available: false,
            release_notes: String::new(),
            html_url: release.html_url,
            installer_name: None,
            download_url: None,
            sha256_url: None,
            size_bytes: None,
        });
    }

    let latest_ver = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();

    // Prioriza o instalador universal (Auralis_Setup_Universal.exe), com fallback para legado x64 ou *Setup*.exe
    let setup_asset = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(INSTALLER_ASSET_NAME))
        .or_else(|| {
            release
                .assets
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case(LEGACY_INSTALLER_ASSET_NAME))
        })
        .or_else(|| {
            release.assets.iter().find(|a| {
                let l = a.name.to_ascii_lowercase();
                l.contains("setup") && l.ends_with(".exe")
            })
        });

    let sha_asset = setup_asset.and_then(|sa| {
        let exact_sha = format!("{}.sha256", sa.name);
        release
            .assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(&exact_sha))
    });

    let update_available =
        is_newer_version(&cur.version, &latest_ver) && setup_asset.is_some();

    Ok(UpdateCheckResult {
        current_version: cur.version,
        current_build: cur.build,
        latest_version: latest_ver,
        tag_name: release.tag_name,
        update_available,
        release_notes: release.body.unwrap_or_default(),
        html_url: release.html_url,
        installer_name: setup_asset.map(|a| a.name.clone()),
        download_url: setup_asset.map(|a| a.browser_download_url.clone()),
        sha256_url: sha_asset.map(|a| a.browser_download_url.clone()),
        size_bytes: setup_asset.map(|a| a.size),
    })
}

/// Baixa o instalador oficial (`Auralis_Setup_x64.exe`) em `%TEMP%\Auralis_Update_<ver>.exe`
/// com progresso em tempo real e validação SHA-256 (igual ao `networkUpdateService.ts` do Turbo IDE).
pub async fn download_installer_update<F>(
    version_label: &str,
    download_url: &str,
    sha256_url: Option<&str>,
    mut on_progress: F,
) -> Result<(PathBuf, String), String>
where
    F: FnMut(UpdateProgressEvent),
{
    let safe_ver: String = version_label
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.')
        .collect();
    let dest_installer = std::env::temp_dir().join(format!(
        "Auralis_Update_{}.exe",
        if safe_ver.is_empty() { "new" } else { &safe_ver }
    ));

    let client = build_http_client(300)?;
    let resp = client
        .get(download_url)
        .send()
        .await
        .map_err(|e| format!("Falha ao baixar instalador do GitHub: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Erro HTTP {} ao baixar instalador", resp.status()));
    }

    let total_bytes = resp.content_length();
    let mut file = std::fs::File::create(&dest_installer)
        .map_err(|e| format!("Falha ao criar instalador temporário em %TEMP%: {e}"))?;

    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut stream = resp.bytes_stream();

    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res.map_err(|e| {
            let _ = std::fs::remove_file(&dest_installer);
            format!("Conexão interrompida durante o download: {e}")
        })?;
        file.write_all(&chunk).map_err(|e| {
            let _ = std::fs::remove_file(&dest_installer);
            format!("Falha ao gravar instalador temporário: {e}")
        })?;
        hasher.update(&chunk);
        downloaded += chunk.len() as u64;

        if last_emit.elapsed() >= Duration::from_millis(75) {
            let pct = total_bytes
                .filter(|&t| t > 0)
                .map(|t| ((downloaded.saturating_mul(100)) / t).min(99) as u8)
                .unwrap_or(0);
            on_progress(UpdateProgressEvent {
                downloaded_bytes: downloaded,
                total_bytes,
                percent: pct,
                stage: "downloading".to_string(),
            });
            last_emit = Instant::now();
        }
    }

    file.flush()
        .map_err(|e| format!("Falha ao finalizar gravação do instalador: {e}"))?;
    drop(file);

    if downloaded < 1024 * 100 {
        let _ = std::fs::remove_file(&dest_installer);
        return Err("Instalador baixado está incompleto ou corrompido.".to_string());
    }

    on_progress(UpdateProgressEvent {
        downloaded_bytes: downloaded,
        total_bytes,
        percent: 99,
        stage: "verifying".to_string(),
    });

    let computed_sha = format!("{:x}", hasher.finalize());

    if let Some(sha_url) = sha256_url {
        if let Ok(sha_resp) = client.get(sha_url).send().await {
            if sha_resp.status().is_success() {
                let sha_text = sha_resp.text().await.unwrap_or_default();
                if let Some(expected_sha) = parse_sha256_text(&sha_text) {
                    if expected_sha != computed_sha {
                        let _ = std::fs::remove_file(&dest_installer);
                        return Err(format!(
                            "Falha de integridade SHA-256! Esperado {expected_sha}, recebido {computed_sha}"
                        ));
                    }
                }
            }
        }
    }

    on_progress(UpdateProgressEvent {
        downloaded_bytes: downloaded,
        total_bytes: Some(downloaded),
        percent: 100,
        stage: "ready".to_string(),
    });

    Ok((dest_installer, computed_sha))
}

/// Dispara o instalador baixado em modo `/UPDATE /AUTO_RESTART` (exatamente como o Arduino Turbo IDE),
/// pulando todas as telas do wizard, fechando silenciosamente e reabrindo atualizado.
pub fn spawn_installer_update(installer_path: &Path) -> Result<(), String> {
    if !installer_path.exists() {
        return Err("Arquivo do instalador baixado não localizado em %TEMP%.".to_string());
    }
    std::process::Command::new(installer_path)
        .args(["/UPDATE", "/AUTO_RESTART"])
        .spawn()
        .map_err(|e| format!("Falha ao iniciar o instalador de atualização: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_embedded_version_json() {
        let info = get_app_version_info();
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert!(info.build >= 1);
        #[cfg(target_arch = "aarch64")]
        assert!(info.target.contains("ARM64"));
        #[cfg(not(target_arch = "aarch64"))]
        assert!(info.target.contains("x64"));
    }

    #[test]
    fn semver_comparison_works() {
        assert!(is_newer_version("1.0.0", "1.0.1"));
        assert!(is_newer_version("1.0.9", "1.1.0"));
        assert!(is_newer_version("1.9.9", "2.0.0"));
        assert!(is_newer_version("v1.1.1", "v1.1.2"));
        assert!(!is_newer_version("1.1.2", "1.1.2"));
        assert!(!is_newer_version("1.2.0", "1.1.9"));
    }

    #[test]
    fn sha256_manifest_parser_works() {
        let digest = "a3f5c8e1d2b4907654321fedcba9876543210abcdef0123456789abcdef01234";
        assert_eq!(
            parse_sha256_text(&format!("{digest}  Auralis_Setup_x64.exe\n")).as_deref(),
            Some(digest)
        );
        assert_eq!(parse_sha256_text("invalido"), None);
    }

    #[test]
    fn extracts_tag_from_web_redirect_url() {
        assert_eq!(
            extract_tag_from_release_url(
                "https://github.com/ArthurA32/auralis/releases/tag/v1.1.2"
            )
            .as_deref(),
            Some("v1.1.2")
        );
        assert_eq!(
            extract_tag_from_release_url("https://github.com/ArthurA32/auralis/releases"),
            None
        );
    }
}
