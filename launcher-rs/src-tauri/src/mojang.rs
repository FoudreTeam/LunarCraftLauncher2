//! Fichiers de Minecraft (version, bibliothèques, ressources) depuis les serveurs de Mojang.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::download::{DlItem, Hash};
use crate::error::{AppError, AppResult};
use crate::paths::{self, GamePaths};
use crate::system;

const VERSION_MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const RESOURCES: &str = "https://resources.download.minecraft.net";

/// Version de Minecraft prête à être préparée.
pub struct Vanilla {
    pub json: Value,
    pub downloads: Vec<DlItem>,
    /// Bibliothèques Mojang pour le classpath : clé sans version → chemin.
    pub classpath_libs: Vec<(String, PathBuf)>,
    /// Archives de bibliothèques natives à extraire avant le lancement.
    pub natives: Vec<(PathBuf, Vec<String>)>,
}

/// Fonctionnalités prises en compte par les règles des arguments.
#[derive(Default, Clone)]
pub struct Features {
    pub custom_resolution: bool,
    pub quick_play_multiplayer: bool,
}

/// Évalue une liste de règles Mojang : la dernière règle qui correspond l'emporte.
pub fn rules_allow(rules: Option<&Value>, features: &Features) -> bool {
    let rules = match rules.and_then(Value::as_array) {
        None => return true,
        Some(r) if r.is_empty() => return true,
        Some(r) => r,
    };
    let mut allowed = false;
    for rule in rules {
        let mut matches = true;
        if let Some(os) = rule.get("os") {
            if let Some(name) = os.get("name").and_then(Value::as_str) {
                matches &= name == system::os_name();
            }
            if let Some(arch) = os.get("arch").and_then(Value::as_str) {
                matches &= match arch {
                    "x86" => system::arch_name() == "x86",
                    "x64" | "x86_64" | "amd64" => system::arch_name() == "x64",
                    "arm64" | "aarch64" => system::arch_name() == "arm64",
                    _ => false,
                };
            }
        }
        if let Some(f) = rule.get("features").and_then(Value::as_object) {
            for (k, v) in f {
                let want = v.as_bool().unwrap_or(false);
                let have = match k.as_str() {
                    "has_custom_resolution" => features.custom_resolution,
                    "is_quick_play_multiplayer" => features.quick_play_multiplayer,
                    _ => false,
                };
                matches &= want == have;
            }
        }
        if matches {
            allowed = rule.get("action").and_then(Value::as_str) == Some("allow");
        }
    }
    allowed
}

/// Lit un JSON local s'il correspond à l'empreinte attendue, sinon le télécharge.
async fn json_cached(client: &reqwest::Client, url: &str, path: &Path, sha1: Option<&str>) -> AppResult<Value> {
    if let Ok(bytes) = std::fs::read(path) {
        let ok = match sha1 {
            Some(h) => crate::download::hash_file(path, "sha1").map(|v| v.eq_ignore_ascii_case(h)).unwrap_or(false),
            None => false,
        };
        if ok {
            if let Ok(v) = serde_json::from_slice(&bytes) {
                return Ok(v);
            }
        }
    }
    let mut last = String::new();
    for attempt in 0..4 {
        match client.get(url).timeout(std::time::Duration::from_secs(30)).send().await {
            Ok(res) if res.status().is_success() => match res.bytes().await {
                Ok(bytes) => {
                    if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                        if let Some(dir) = path.parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        let _ = std::fs::write(path, &bytes);
                        return Ok(v);
                    }
                    last = tr!("réponse invalide", "invalid response");
                }
                Err(e) => last = e.to_string(),
            },
            Ok(res) => last = format!("HTTP {}", res.status()),
            Err(e) => last = e.to_string(),
        }
        tokio::time::sleep(std::time::Duration::from_millis(500 * (attempt + 1))).await;
    }
    // Hors ligne : la copie locale fait l'affaire même sans empreinte connue.
    if let Ok(bytes) = std::fs::read(path) {
        if let Ok(v) = serde_json::from_slice(&bytes) {
            tracing::warn!("{url} injoignable, copie locale utilisée");
            return Ok(v);
        }
    }
    Err(AppError::network(tr!("Impossible de joindre les serveurs de Minecraft", "Couldn't reach the Minecraft servers"), last))
}

pub async fn resolve(client: &reqwest::Client, gp: &GamePaths, version: &str) -> AppResult<Vanilla> {
    let manifest = json_cached(client, VERSION_MANIFEST, &gp.versions.join("version_manifest_v2.json"), None).await?;
    let entry = manifest
        .get("versions")
        .and_then(Value::as_array)
        .and_then(|v| v.iter().find(|e| e.get("id").and_then(Value::as_str) == Some(version)))
        .ok_or_else(|| AppError::other(tr!("Version inconnue", "Unknown version"), tr!("Minecraft {version} est introuvable chez Mojang.", "Minecraft {version} can't be found at Mojang.")))?;
    let url = entry.get("url").and_then(Value::as_str).unwrap_or_default();
    let sha1 = entry.get("sha1").and_then(Value::as_str);
    let json = json_cached(client, url, &gp.versions.join(version).join(format!("{version}.json")), sha1).await?;

    let mut downloads = Vec::new();

    // Jar du client (utilisé par Forge pour reconstruire le jeu).
    if let Some(client_dl) = json.pointer("/downloads/client") {
        downloads.push(DlItem {
            url: str_of(client_dl, "url"),
            path: gp.versions.join(version).join(format!("{version}.jar")),
            size: client_dl.get("size").and_then(Value::as_u64),
            hash: client_dl.get("sha1").and_then(Value::as_str).map(|h| Hash::Sha1(h.into())),
            kind: "library",
        });
    }

    // Index et objets des ressources (sons, langues, textures).
    if let Some(ai) = json.get("assetIndex") {
        let id = str_of(ai, "id");
        let index_path = gp.assets.join("indexes").join(format!("{id}.json"));
        let index = json_cached(client, &str_of(ai, "url"), &index_path, ai.get("sha1").and_then(Value::as_str)).await?;
        if let Some(objects) = index.get("objects").and_then(Value::as_object) {
            for obj in objects.values() {
                let hash = str_of(obj, "hash");
                if hash.len() < 2 {
                    continue;
                }
                let sub = &hash[..2];
                downloads.push(DlItem {
                    url: format!("{RESOURCES}/{sub}/{hash}"),
                    path: gp.assets.join("objects").join(sub).join(&hash),
                    size: obj.get("size").and_then(Value::as_u64),
                    hash: Some(Hash::Sha1(hash.clone())),
                    kind: "asset",
                });
            }
        }
    }

    // Bibliothèques.
    let mut classpath_libs = Vec::new();
    let mut natives = Vec::new();
    let features = Features::default();
    for lib in json.get("libraries").and_then(Value::as_array).cloned().unwrap_or_default() {
        if !rules_allow(lib.get("rules"), &features) {
            continue;
        }
        let name = str_of(&lib, "name");
        let exclude: Vec<String> = lib
            .pointer("/extract/exclude")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
            .unwrap_or_else(|| vec!["META-INF/".into()]);

        // Anciennes versions : natives dans « classifiers ».
        if let Some(natives_map) = lib.get("natives") {
            let key = natives_map
                .get(system::os_name())
                .and_then(Value::as_str)
                .map(|k| k.replace("${arch}", if system::arch_name() == "x86" { "32" } else { "64" }));
            if let Some(art) = key.and_then(|k| lib.pointer(&format!("/downloads/classifiers/{k}")).cloned()) {
                if let Some(item) = lib_item(gp, &art) {
                    natives.push((item.path.clone(), exclude.clone()));
                    downloads.push(item);
                }
            }
            continue;
        }

        let Some(art) = lib.pointer("/downloads/artifact") else { continue };
        let Some(item) = lib_item(gp, art) else { continue };

        // 1.19+ : bibliothèques natives nommées « …:natives-<os>[-<arch>] ».
        if let Some(classifier) = name.split(':').nth(3).filter(|c| c.starts_with("natives-")) {
            let arch = classifier.trim_start_matches("natives-").split_once('-').map(|(_, a)| a).unwrap_or("x64");
            if arch != system::arch_name() {
                continue;
            }
            natives.push((item.path.clone(), exclude));
            downloads.push(item);
            continue;
        }

        classpath_libs.push((crate::maven::mojang_versionless(&name), item.path.clone()));
        downloads.push(item);
    }

    Ok(Vanilla { json, downloads, classpath_libs, natives })
}

fn lib_item(gp: &GamePaths, art: &Value) -> Option<DlItem> {
    let rel = art.get("path").and_then(Value::as_str)?;
    let url = art.get("url").and_then(Value::as_str).filter(|u| !u.is_empty())?;
    Some(DlItem {
        url: url.to_string(),
        path: paths::safe_join(&gp.libraries, rel)?,
        size: art.get("size").and_then(Value::as_u64),
        hash: art.get("sha1").and_then(Value::as_str).map(|h| Hash::Sha1(h.into())),
        kind: "library",
    })
}

fn str_of(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

/// Extrait les bibliothèques natives dans `dir` (vidé au préalable).
pub fn extract_natives(natives: &[(PathBuf, Vec<String>)], dir: &Path) -> AppResult<()> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| AppError::io(tr!("Préparation des bibliothèques natives", "Preparing native libraries"), e))?;
    for (archive, exclude) in natives {
        let file = std::fs::File::open(archive).map_err(|e| AppError::io(tr!("Lecture d'une bibliothèque native", "Reading a native library"), e))?;
        let mut zip = zip::ZipArchive::new(file)
            .map_err(|e| AppError::other(tr!("Bibliothèque native abîmée", "Damaged native library"), format!("{}: {e}", archive.display())))?;
        for i in 0..zip.len() {
            let mut entry = match zip.by_index(i) {
                Ok(e) => e,
                Err(_) => continue,
            };
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().to_string();
            if exclude.iter().any(|x| name.contains(x.as_str())) || name.ends_with(".git") || name.ends_with(".sha1") {
                continue;
            }
            let file_name = name.rsplit('/').next().unwrap_or(&name).to_string();
            if file_name.is_empty() {
                continue;
            }
            let Some(out_path) = paths::safe_join(dir, &file_name) else { continue };
            let mut out = std::fs::File::create(&out_path).map_err(|e| AppError::io(tr!("Extraction des natives", "Extracting natives"), e))?;
            std::io::copy(&mut entry, &mut out).map_err(|e| AppError::io(tr!("Extraction des natives", "Extracting natives"), e))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rules() {
        let f = Features::default();
        assert!(rules_allow(None, &f));
        let only_os = json!([{"action": "allow", "os": {"name": system::os_name()}}]);
        assert!(rules_allow(Some(&only_os), &f));
        let other = json!([{"action": "allow", "os": {"name": "nope"}}]);
        assert!(!rules_allow(Some(&other), &f));
        let disallow = json!([{"action": "allow"}, {"action": "disallow", "os": {"name": system::os_name()}}]);
        assert!(!rules_allow(Some(&disallow), &f));
        let feat = json!([{"action": "allow", "features": {"has_custom_resolution": true}}]);
        assert!(!rules_allow(Some(&feat), &f));
        assert!(rules_allow(Some(&feat), &Features { custom_resolution: true, ..Default::default() }));
    }
}
