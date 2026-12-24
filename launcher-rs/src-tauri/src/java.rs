//! Java fourni par le launcher (Eclipse Temurin), téléchargé une seule fois.
//!
//! Le launcher utilise toujours son propre Java, de la version demandée par Minecraft,
//! sauf si le joueur en a choisi un autre dans les réglages : c'est ce qui évite la
//! plupart des plantages au démarrage.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::download::{self, DlItem, FileIndex, Hash, ProgressFn};
use crate::error::{AppError, AppResult};
use crate::paths::GamePaths;
use crate::system;

#[derive(Debug, Serialize, Deserialize)]
struct Marker {
    major: u32,
    release: String,
    java: PathBuf,
}

fn java_binary_name() -> &'static str {
    if cfg!(windows) {
        "javaw.exe"
    } else {
        "java"
    }
}

fn runtime_dir(gp: &GamePaths, major: u32) -> PathBuf {
    gp.runtime.join(format!("java-{major}"))
}

/// Java déjà installé par le launcher (nouveau ou ancien), s'il existe.
pub fn find_installed(gp: &GamePaths, major: u32) -> Option<PathBuf> {
    let marker = runtime_dir(gp, major).join("lunarcraft-java.json");
    if let Some(m) = std::fs::read_to_string(&marker).ok().and_then(|t| serde_json::from_str::<Marker>(&t).ok()) {
        if m.major == major && m.java.is_file() {
            return Some(m.java);
        }
    }
    // Java installé par l'ancien launcher (runtime/x64/<jdk>/).
    let legacy = gp.runtime.join("x64");
    for entry in std::fs::read_dir(&legacy).ok()?.flatten() {
        let home = entry.path();
        let release = std::fs::read_to_string(home.join("release")).unwrap_or_default();
        let version = release
            .lines()
            .find_map(|l| l.strip_prefix("JAVA_VERSION=").map(|v| v.trim_matches('"').to_string()))
            .unwrap_or_default();
        let found_major = version.split(['.', '+', '-']).next().and_then(|v| v.parse::<u32>().ok());
        let bin = home.join("bin").join(java_binary_name());
        if found_major == Some(major) && bin.is_file() {
            return Some(bin);
        }
    }
    None
}

/// Renvoie un Java utilisable pour la version demandée, en le téléchargeant si besoin.
pub async fn ensure(
    client: &reqwest::Client,
    gp: &GamePaths,
    major: u32,
    index: std::sync::Arc<FileIndex>,
    cancel: &CancellationToken,
    on_progress: ProgressFn,
) -> AppResult<PathBuf> {
    if let Some(java) = find_installed(gp, major) {
        return Ok(java);
    }
    tracing::info!("Téléchargement de Java {major}");

    let (os, ext) = match system::os_name() {
        "windows" => ("windows", "zip"),
        "osx" => ("mac", "tar.gz"),
        _ => ("linux", "tar.gz"),
    };
    let arch = match system::arch_name() {
        "arm64" => "aarch64",
        "x86" => "x32",
        _ => "x64",
    };
    let api = format!(
        "https://api.adoptium.net/v3/assets/latest/{major}/hotspot?architecture={arch}&image_type=jre&os={os}&vendor=eclipse"
    );
    let info: Value = client
        .get(&api)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| AppError::network(tr!("Impossible de trouver Java", "Couldn't find Java"), e))?
        .json()
        .await
        .map_err(|e| AppError::network(tr!("Réponse invalide du service Java (Adoptium)", "Invalid response from the Java service (Adoptium)"), e))?;
    let pkg = info
        .as_array()
        .and_then(|a| a.first())
        .and_then(|e| e.pointer("/binary/package"))
        .ok_or_else(|| AppError::other(tr!("Java introuvable", "Java not found"), tr!("Aucun Java {major} disponible pour cet ordinateur.", "No Java {major} available for this computer.")))?;
    let link = pkg.get("link").and_then(Value::as_str).unwrap_or_default().to_string();
    let name = pkg.get("name").and_then(Value::as_str).unwrap_or("java.archive").to_string();
    if !name.ends_with(ext) || link.is_empty() {
        return Err(AppError::other(tr!("Java introuvable", "Java not found"), tr!("Archive Java inattendue.", "Unexpected Java archive.")));
    }
    let archive = gp.runtime.join(&name);
    let item = DlItem {
        url: link,
        path: archive.clone(),
        size: pkg.get("size").and_then(Value::as_u64),
        hash: pkg.get("checksum").and_then(Value::as_str).map(|h| Hash::Sha256(h.to_lowercase())),
        kind: "java",
    };
    let todo = download::verify(vec![item], index.clone(), false, cancel, |_, _| {}).await?;
    download::download_all(client, todo, index, cancel, on_progress).await?;

    let dir = runtime_dir(gp, major);
    let staging = gp.runtime.join(format!("java-{major}.extraction"));
    let archive2 = archive.clone();
    let staging2 = staging.clone();
    tokio::task::spawn_blocking(move || extract(&archive2, &staging2))
        .await
        .map_err(|e| AppError::other(tr!("Installation de Java", "Installing Java"), e.to_string()))??;

    let _ = std::fs::remove_dir_all(&dir);
    std::fs::rename(&staging, &dir).map_err(|e| AppError::io(tr!("Installation de Java", "Installing Java"), e))?;
    let _ = std::fs::remove_file(&archive);

    let java = find_binary(&dir)
        .ok_or_else(|| AppError::other(tr!("Installation de Java", "Installing Java"), tr!("Java a été téléchargé mais son exécutable est introuvable.", "Java was downloaded but its executable can't be found.")))?;
    let release = java
        .ancestors()
        .nth(2)
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let marker = Marker { major, release, java: java.clone() };
    let _ = std::fs::write(dir.join("lunarcraft-java.json"), serde_json::to_string_pretty(&marker).unwrap_or_default());
    Ok(java)
}

fn find_binary(dir: &Path) -> Option<PathBuf> {
    let candidates = |root: &Path| {
        [
            root.join("bin").join(java_binary_name()),
            root.join("Contents").join("Home").join("bin").join(java_binary_name()),
        ]
    };
    for c in candidates(dir) {
        if c.is_file() {
            return Some(c);
        }
    }
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        for c in candidates(&entry.path()) {
            if c.is_file() {
                return Some(c);
            }
        }
    }
    None
}

fn extract(archive: &Path, to: &Path) -> AppResult<()> {
    let _ = std::fs::remove_dir_all(to);
    std::fs::create_dir_all(to).map_err(|e| AppError::io(tr!("Installation de Java", "Installing Java"), e))?;
    let file = std::fs::File::open(archive).map_err(|e| AppError::io(tr!("Installation de Java", "Installing Java"), e))?;
    let name = archive.to_string_lossy().to_lowercase();
    if name.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(file).map_err(|e| AppError::other(tr!("Archive Java abîmée", "Damaged Java archive"), e.to_string()))?;
        zip.extract(to).map_err(|e| AppError::other(tr!("Installation de Java", "Installing Java"), e.to_string()))?;
    } else {
        let gz = flate2::read::GzDecoder::new(file);
        let mut tar = tar::Archive::new(gz);
        tar.unpack(to).map_err(|e| AppError::io(tr!("Installation de Java", "Installing Java"), e))?;
    }
    Ok(())
}

/// Version majeure demandée par Minecraft (javaVersion.majorVersion), 17 par défaut.
pub fn required_major(version_json: &Value) -> u32 {
    version_json
        .pointer("/javaVersion/majorVersion")
        .and_then(Value::as_u64)
        .map(|v| v as u32)
        .unwrap_or(17)
}
