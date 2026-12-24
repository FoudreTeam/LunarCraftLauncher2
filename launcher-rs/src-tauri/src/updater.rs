//! Mise à jour du launcher : même mécanisme que l'ancien launcher (electron-updater).
//!
//! Les versions sont publiées sur GitHub avec un fichier latest.yml (latest-linux.yml…)
//! qui donne le nom de l'installeur, sa taille et son empreinte SHA-512. L'ancien
//! launcher sait donc se mettre à jour vers celui-ci, et celui-ci lit le même flux.

use std::path::PathBuf;
use std::time::Duration;

use base64::Engine as _;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::Digest as _;
use tokio::io::AsyncWriteExt;

use crate::error::{AppError, AppResult};

pub const REPO: &str = "FoudreTeam/LunarCraftLauncher2";

#[derive(Debug, Clone, Deserialize)]
pub struct LatestYml {
    pub version: String,
    pub path: String,
    pub sha512: String,
    #[serde(default)]
    pub files: Vec<YmlFile>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct YmlFile {
    pub url: String,
    pub sha512: String,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub notes: String,
    pub date: String,
    pub size: u64,
    #[serde(skip)]
    pub tag: String,
    #[serde(skip)]
    pub file: String,
    #[serde(skip)]
    pub sha512: String,
}

fn yml_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "latest.yml"
    } else if cfg!(target_os = "macos") {
        "latest-mac.yml"
    } else {
        "latest-linux.yml"
    }
}

pub fn current_version() -> semver::Version {
    // Développement : LUNARCRAFT_TEST_UPDATE=3.0.0 fait croire à une ancienne version (test du mini launcher).
    #[cfg(debug_assertions)]
    if let Some(v) = std::env::var("LUNARCRAFT_TEST_UPDATE").ok().and_then(|v| semver::Version::parse(&v).ok()) {
        return v;
    }
    semver::Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or_else(|_| semver::Version::new(0, 0, 0))
}

fn parse_version(v: &str) -> Option<semver::Version> {
    semver::Version::parse(v.trim().trim_start_matches('v')).ok()
}

async fn fetch_yml(client: &reqwest::Client, url: &str) -> Result<LatestYml, String> {
    let res = client.get(url).timeout(Duration::from_secs(20)).send().await.map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        return Err(format!("HTTP {}", res.status()));
    }
    let text = res.text().await.map_err(|e| e.to_string())?;
    serde_yaml::from_str(&text).map_err(|e| e.to_string())
}

/// Cherche une version plus récente que celle-ci.
pub async fn check(client: &reqwest::Client, allow_prerelease: bool) -> AppResult<Option<UpdateInfo>> {
    // 1. Liste des versions via l'API GitHub (notes de version incluses).
    let api = format!("https://api.github.com/repos/{REPO}/releases?per_page=15");
    let mut release: Option<(String, String, String)> = None; // (tag, notes, date)
    match client
        .get(&api)
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(15))
        .send()
        .await
    {
        Ok(res) if res.status().is_success() => {
            let list: Vec<Value> = res.json().await.unwrap_or_default();
            let mut best: Option<(semver::Version, &Value)> = None;
            for r in &list {
                if r.get("draft").and_then(Value::as_bool).unwrap_or(false) {
                    continue;
                }
                if !allow_prerelease && r.get("prerelease").and_then(Value::as_bool).unwrap_or(false) {
                    continue;
                }
                let Some(v) = r.get("tag_name").and_then(Value::as_str).and_then(parse_version) else { continue };
                if !allow_prerelease && !v.pre.is_empty() {
                    continue;
                }
                if best.as_ref().map(|(b, _)| v > *b).unwrap_or(true) {
                    best = Some((v, r));
                }
            }
            if let Some((_, r)) = best {
                let s = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                release = Some((s("tag_name"), s("body"), s("published_at")));
            }
        }
        Ok(res) => tracing::warn!("API GitHub : HTTP {}", res.status()),
        Err(e) => tracing::warn!("API GitHub injoignable : {e}"),
    }

    // 2. Fichier latest.yml de cette version (ou de la dernière, si l'API est indisponible).
    let (yml, tag, notes, date) = match release {
        Some((tag, notes, date)) => {
            let url = format!("https://github.com/{REPO}/releases/download/{tag}/{}", yml_name());
            let yml = fetch_yml(client, &url)
                .await
                .map_err(|e| AppError::network(tr!("Impossible de vérifier les mises à jour", "Couldn't check for updates"), e))?;
            (yml, tag, notes, date)
        }
        None => {
            let url = format!("https://github.com/{REPO}/releases/latest/download/{}", yml_name());
            let yml = fetch_yml(client, &url)
                .await
                .map_err(|e| AppError::network(tr!("Impossible de vérifier les mises à jour", "Couldn't check for updates"), e))?;
            let tag = yml.version.clone();
            (yml, tag, String::new(), String::new())
        }
    };

    let Some(remote) = parse_version(&yml.version) else { return Ok(None) };
    if remote <= current_version() {
        return Ok(None);
    }
    let file = yml.files.first().map(|f| f.url.clone()).unwrap_or_else(|| yml.path.clone());
    let sha512 = yml.files.first().map(|f| f.sha512.clone()).unwrap_or_else(|| yml.sha512.clone());
    Ok(Some(UpdateInfo {
        version: yml.version.clone(),
        notes,
        date,
        size: yml.files.first().and_then(|f| f.size).unwrap_or(0),
        tag,
        file,
        sha512,
    }))
}

/// Télécharge l'installeur et vérifie son empreinte SHA-512.
pub async fn download(client: &reqwest::Client, info: &UpdateInfo, on_progress: impl Fn(u64, u64)) -> AppResult<PathBuf> {
    if info.file.contains('/') || info.file.contains('\\') || info.file.contains("..") {
        return Err(AppError::other(tr!("Mise à jour invalide", "Invalid update"), tr!("Nom d'installeur inattendu.", "Unexpected installer name.")));
    }
    let url = format!("https://github.com/{REPO}/releases/download/{}/{}", info.tag, urlencoding::encode(&info.file));
    let dir = std::env::temp_dir().join("lunarcraft-launcher-update");
    tokio::fs::create_dir_all(&dir).await.map_err(|e| AppError::io(tr!("Mise à jour", "Update"), e))?;
    let path = dir.join(&info.file);

    let res = client
        .get(&url)
        .timeout(Duration::from_secs(60 * 20))
        .send()
        .await
        .map_err(|e| AppError::network(tr!("Téléchargement de la mise à jour impossible", "Couldn't download the update"), e))?;
    if !res.status().is_success() {
        return Err(AppError::network(tr!("Téléchargement de la mise à jour impossible", "Couldn't download the update"), format!("HTTP {}", res.status())));
    }
    let total = res.content_length().unwrap_or(info.size);
    let mut file = tokio::fs::File::create(&path).await.map_err(|e| AppError::io(tr!("Mise à jour", "Update"), e))?;
    let mut hasher = sha2::Sha512::new();
    let mut done = 0u64;
    let mut body = res.bytes_stream();
    while let Some(chunk) = body.next().await {
        let chunk = chunk.map_err(|e| AppError::network(tr!("Téléchargement de la mise à jour interrompu", "Update download interrupted"), e))?;
        hasher.update(&chunk);
        file.write_all(&chunk).await.map_err(|e| AppError::io(tr!("Mise à jour", "Update"), e))?;
        done += chunk.len() as u64;
        on_progress(done, total);
    }
    file.flush().await.map_err(|e| AppError::io(tr!("Mise à jour", "Update"), e))?;
    drop(file);
    let actual = base64::engine::general_purpose::STANDARD.encode(hasher.finalize());
    if actual != info.sha512 {
        let _ = tokio::fs::remove_file(&path).await;
        return Err(AppError::other(
            tr!("Mise à jour abîmée", "Damaged update"),
            tr!("Le fichier de mise à jour téléchargé est abîmé. Réessayez dans un instant.", "The downloaded update file is damaged. Try again in a moment."),
        ));
    }
    Ok(path)
}

/// Lance l'installeur. L'appelant doit fermer le launcher juste après.
pub fn install(installer: &std::path::Path) -> AppResult<()> {
    #[cfg(target_os = "windows")]
    {
        // /P : installation avec barre de progression, sans questions ; /R : relance le launcher après.
        std::process::Command::new(installer)
            .args(["/P", "/R"])
            .spawn()
            .map_err(|e| AppError::io(tr!("Lancement de l'installeur", "Starting the installer"), e))?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        let current = std::env::var_os("APPIMAGE").map(PathBuf::from).ok_or_else(|| {
            AppError::other(tr!("Mise à jour", "Update"), tr!("Mise à jour automatique disponible uniquement pour la version AppImage.", "Automatic updates are only available for the AppImage version."))
        })?;
        let tmp = current.with_extension("new");
        std::fs::copy(installer, &tmp).map_err(|e| AppError::io(tr!("Mise à jour", "Update"), e))?;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)).map_err(|e| AppError::io(tr!("Mise à jour", "Update"), e))?;
        std::fs::rename(&tmp, &current).map_err(|e| AppError::io(tr!("Mise à jour", "Update"), e))?;
        std::process::Command::new(&current).spawn().map_err(|e| AppError::io(tr!("Relance du launcher", "Restarting the launcher"), e))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(installer)
            .spawn()
            .map_err(|e| AppError::io(tr!("Ouverture de la mise à jour", "Opening the update"), e))?;
        Ok(())
    }
}
