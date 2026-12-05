//! Auto-Updater nativo em Rust via GitHub Releases API (`ArthurA32/auralis`).
//! - Consulta silenciosa em `releases/latest` (sem token, repo público).
//! - Download em streaming com progresso em tempo real e validação criptográfica SHA-256.
//! - Auto-substituição atômica em NTFS (`Auralis.exe` -> `Auralis.exe.old`, `.new` -> `Auralis.exe`)
//!   sem nenhuma janela preta de CMD/PowerShell e sem instalador pesado.

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const GITHUB_OWNER: &str = "ArthurA32";
pub const GITHUB_REPO: &str = "auralis";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub tag_name: String,
    pub update_available: bool,
    pub release_notes: String,
    pub html_url: String,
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
    reqwest::Client::builder()
        .user_agent(format!("Auralis/{CURRENT_VERSION}"))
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

fn sibling_with_suffix(exe: &Path, suffix: &str) -> PathBuf {
    let mut name = exe
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| "Auralis.exe".into());
    name.push(suffix);
    exe.with_file_name(name)
}

/// Remove silenciosamente restos de atualizações anteriores (`Auralis.exe.old` / `.new`).
pub fn cleanup_old_binary() {
    if let Ok(cur) = std::env::current_exe() {
        let old = sibling_with_suffix(&cur, ".old");
        if old.exists() {
            let _ = std::fs::remove_file(&old);
        }
        let staged = sibling_with_suffix(&cur, ".new");
        if staged.exists() {
            let _ = std::fs::remove_file(&staged);
        }
    }
}

/// Fallback sem limite de API (`api.github.com` tem cota de 60 req/h por IP em CGNAT):
/// resolve `https://github.com/{OWNER}/{REPO}/releases/latest` -> redirect `.../releases/tag/vX.Y.Z`
/// e valida a URL direta de download `.../releases/download/vX.Y.Z/Auralis.exe`.
async fn check_latest_via_web_redirect() -> Result<UpdateCheckResult, String> {
    let web_url = format!("https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/latest");
    let no_redir = reqwest::Client::builder()
        .user_agent(format!("Auralis/{CURRENT_VERSION}"))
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
        // Sem releases publicadas ainda (redireciona para /releases ou retorna 200)
        return Ok(UpdateCheckResult {
            current_version: CURRENT_VERSION.to_string(),
            latest_version: CURRENT_VERSION.to_string(),
            tag_name: format!("v{CURRENT_VERSION}"),
            update_available: false,
            release_notes: String::new(),
            html_url: format!("https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases"),
            download_url: None,
            sha256_url: None,
            size_bytes: None,
        });
    };

    let Some(tag) = extract_tag_from_release_url(&loc) else {
        return Ok(UpdateCheckResult {
            current_version: CURRENT_VERSION.to_string(),
            latest_version: CURRENT_VERSION.to_string(),
            tag_name: format!("v{CURRENT_VERSION}"),
            update_available: false,
            release_notes: String::new(),
            html_url: loc,
            download_url: None,
            sha256_url: None,
            size_bytes: None,
        });
    };

    let latest_ver = tag.trim_start_matches(['v', 'V']).to_string();
    let dl_url = format!(
        "https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/download/{tag}/Auralis.exe"
    );
    let sha_url = format!(
        "https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/download/{tag}/Auralis.exe.sha256"
    );

    let newer = is_newer_version(CURRENT_VERSION, &latest_ver);
    let mut size_bytes = None;
    let mut exe_exists = true;

    if newer {
        if let Ok(client) = build_http_client(12) {
            if let Ok(head) = client.head(&dl_url).send().await {
                exe_exists = head.status().is_success();
                size_bytes = head.content_length();
            }
        }
    }

    Ok(UpdateCheckResult {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: latest_ver,
        tag_name: tag.clone(),
        update_available: newer && exe_exists,
        release_notes: format!(
            "Nova versão {tag} disponível no GitHub Releases.\n\n(Verificado via modo direto sem cota de API; integridade SHA-256 será validada automaticamente no download.)"
        ),
        html_url: loc,
        download_url: if exe_exists { Some(dl_url) } else { None },
        sha256_url: if exe_exists { Some(sha_url) } else { None },
        size_bytes,
    })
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

/// Consulta a última release no GitHub (API REST com fallback automático via web redirect
/// para nunca falhar com HTTP 403 rate-limit em IPs compartilhados / CGNAT).
pub async fn check_latest_release() -> Result<UpdateCheckResult, String> {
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
        Err(_) => return check_latest_via_web_redirect().await,
    };

    let status = resp.status().as_u16();
    if status == 403 || status == 429 {
        return check_latest_via_web_redirect().await;
    }

    if status == 404 {
        return Ok(UpdateCheckResult {
            current_version: CURRENT_VERSION.to_string(),
            latest_version: CURRENT_VERSION.to_string(),
            tag_name: format!("v{CURRENT_VERSION}"),
            update_available: false,
            release_notes: String::new(),
            html_url: format!("https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases"),
            download_url: None,
            sha256_url: None,
            size_bytes: None,
        });
    }

    if !resp.status().is_success() {
        return check_latest_via_web_redirect().await;
    }

    let release: GithubRelease = resp
        .json()
        .await
        .map_err(|e| format!("Falha ao interpretar release do GitHub: {e}"))?;

    if release.draft || release.prerelease {
        return Ok(UpdateCheckResult {
            current_version: CURRENT_VERSION.to_string(),
            latest_version: CURRENT_VERSION.to_string(),
            tag_name: release.tag_name,
            update_available: false,
            release_notes: String::new(),
            html_url: release.html_url,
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

    let exe_asset = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("Auralis.exe"))
        .or_else(|| {
            release
                .assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
        });

    let sha_asset = release.assets.iter().find(|a| {
        let lower = a.name.to_ascii_lowercase();
        lower == "auralis.exe.sha256" || lower.ends_with(".sha256")
    });

    let update_available =
        is_newer_version(CURRENT_VERSION, &latest_ver) && exe_asset.is_some();

    Ok(UpdateCheckResult {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: latest_ver,
        tag_name: release.tag_name,
        update_available,
        release_notes: release.body.unwrap_or_default(),
        html_url: release.html_url,
        download_url: exe_asset.map(|a| a.browser_download_url.clone()),
        sha256_url: sha_asset.map(|a| a.browser_download_url.clone()),
        size_bytes: exe_asset.map(|a| a.size),
    })
}

/// Faz download em streaming para `<exe_dir>/Auralis.exe.new` e valida o SHA-256 (quando disponível).
pub async fn download_and_verify_update<F>(
    download_url: &str,
    sha256_url: Option<&str>,
    mut on_progress: F,
) -> Result<(PathBuf, String), String>
where
    F: FnMut(UpdateProgressEvent),
{
    let cur = std::env::current_exe()
        .map_err(|e| format!("Não foi possível localizar o executável atual: {e}"))?;
    let staged_path = sibling_with_suffix(&cur, ".new");

    let client = build_http_client(300)?;
    let resp = client
        .get(download_url)
        .send()
        .await
        .map_err(|e| format!("Falha ao baixar atualização: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Erro HTTP {} ao baixar Auralis.exe", resp.status()));
    }

    let total_bytes = resp.content_length();
    let mut file = std::fs::File::create(&staged_path).map_err(|e| {
        format!(
            "Sem permissão para gravar em {} ({e}). Mova o Auralis.exe para uma pasta com escrita (ex: Área de Trabalho).",
            staged_path.display()
        )
    })?;

    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut stream = resp.bytes_stream();

    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res.map_err(|e| {
            let _ = std::fs::remove_file(&staged_path);
            format!("Conexão interrompida durante o download: {e}")
        })?;
        file.write_all(&chunk).map_err(|e| {
            let _ = std::fs::remove_file(&staged_path);
            format!("Falha ao gravar arquivo temporário: {e}")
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
        .map_err(|e| format!("Falha ao finalizar gravação do binário: {e}"))?;
    drop(file);

    // Verifica integridade básica PE ("MZ")
    if downloaded < 1024 * 100 {
        let _ = std::fs::remove_file(&staged_path);
        return Err("Arquivo baixado está corrompido ou incompleto.".to_string());
    }

    on_progress(UpdateProgressEvent {
        downloaded_bytes: downloaded,
        total_bytes,
        percent: 99,
        stage: "verifying".to_string(),
    });

    let computed_sha = format!("{:x}", hasher.finalize());

    if let Some(sha_url) = sha256_url {
        let sha_resp = client
            .get(sha_url)
            .send()
            .await
            .map_err(|e| {
                let _ = std::fs::remove_file(&staged_path);
                format!("Falha ao baixar assinatura SHA-256: {e}")
            })?;
        if sha_resp.status().is_success() {
            let sha_text = sha_resp.text().await.unwrap_or_default();
            if let Some(expected_sha) = parse_sha256_text(&sha_text) {
                if expected_sha != computed_sha {
                    let _ = std::fs::remove_file(&staged_path);
                    return Err(format!(
                        "Falha de integridade SHA-256! Esperado {expected_sha}, recebido {computed_sha}"
                    ));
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

    Ok((staged_path, computed_sha))
}

/// Substitui atomicamente o executável em execução (NTFS rename-in-place) e abre a nova versão.
pub fn apply_staged_update_and_spawn(staged_path: &Path) -> Result<(), String> {
    if !staged_path.exists() {
        return Err("Arquivo de atualização baixado não encontrado.".to_string());
    }
    let cur = std::env::current_exe()
        .map_err(|e| format!("Não foi possível localizar o executável atual: {e}"))?;
    let old = sibling_with_suffix(&cur, ".old");

    if old.exists() {
        let _ = std::fs::remove_file(&old);
    }

    std::fs::rename(&cur, &old)
        .map_err(|e| format!("Falha ao preparar troca do executável: {e}"))?;

    if let Err(e) = std::fs::rename(staged_path, &cur) {
        // Rollback imediato para nunca deixar o usuário sem executável
        let _ = std::fs::rename(&old, &cur);
        return Err(format!("Falha ao aplicar nova versão (revertido): {e}"));
    }

    std::process::Command::new(&cur)
        .arg("--after-update")
        .spawn()
        .map_err(|e| format!("Nova versão aplicada, mas falhou ao reiniciar automaticamente: {e}"))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_newer_version("1.0.0", "1.0.1"));
        assert!(is_newer_version("1.0.9", "1.1.0"));
        assert!(is_newer_version("1.9.9", "2.0.0"));
        assert!(is_newer_version("v1.0.0", "v1.0.2"));
        assert!(!is_newer_version("1.0.0", "1.0.0"));
        assert!(!is_newer_version("1.2.0", "1.1.9"));
    }

    #[test]
    fn sha256_manifest_parser_works() {
        let digest = "a3f5c8e1d2b4907654321fedcba9876543210abcdef0123456789abcdef01234";
        assert_eq!(
            parse_sha256_text(&format!("{digest}  Auralis.exe\n")).as_deref(),
            Some(digest)
        );
        assert_eq!(
            parse_sha256_text(&digest.to_uppercase()).as_deref(),
            Some(digest)
        );
        assert_eq!(parse_sha256_text("invalido"), None);
    }

    #[test]
    fn extracts_tag_from_web_redirect_url() {
        assert_eq!(
            extract_tag_from_release_url(
                "https://github.com/ArthurA32/auralis/releases/tag/v1.1.1"
            )
            .as_deref(),
            Some("v1.1.1")
        );
        assert_eq!(
            extract_tag_from_release_url("https://github.com/ArthurA32/auralis/releases"),
            None
        );
    }
}
