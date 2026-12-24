//! Dossier mods : exactement les mods de la distribution, rien d'autre.

use std::collections::HashSet;
use std::path::Path;

use crate::distro::ServerFiles;
use crate::download::{self, DlItem, FileIndex};
use crate::error::{AppError, AppResult};

/// Extensions considérées comme des mods (le reste du dossier, ex. dossiers de config, est laissé tel quel).
const MOD_EXTENSIONS: &[&str] = &["jar", "zip", "disabled", "litemod"];

/// Récupère les mods déjà téléchargés par l'ancien launcher (common/modstore) au lieu de les
/// retélécharger. Renvoie les éléments qui restent à télécharger.
pub fn reuse_legacy(files: &ServerFiles, todo: Vec<DlItem>, index: &FileIndex) -> Vec<DlItem> {
    let mut remaining = Vec::with_capacity(todo.len());
    for item in todo {
        let Some(src) = files.legacy_sources.get(&item.path) else {
            remaining.push(item);
            continue;
        };
        let candidate = DlItem { path: src.clone(), ..item.clone() };
        if !src.is_file() || !download::is_valid(&candidate, index, false) {
            remaining.push(item);
            continue;
        }
        if let Some(dir) = item.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Même disque : un simple déplacement, instantané. Sinon une copie.
        let moved = std::fs::rename(src, &item.path).is_ok() || std::fs::copy(src, &item.path).is_ok();
        if moved && download::is_valid(&item, index, false) {
            tracing::info!("Mod récupéré de l'ancien launcher : {}", item.path.display());
        } else {
            remaining.push(item);
        }
    }
    remaining
}

/// Supprime du dossier mods tout ce qui n'est pas dans la distribution.
pub fn clean_mods_dir(mods_dir: &Path, expected: &HashSet<String>) -> AppResult<Vec<String>> {
    let mut removed = Vec::new();
    let entries = match std::fs::read_dir(mods_dir) {
        Ok(e) => e,
        Err(_) => return Ok(removed),
    };
    let mut failed = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_lowercase();
        let is_mod = lower.ends_with(".lcpart")
            || Path::new(&lower)
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| MOD_EXTENSIONS.contains(&e))
                .unwrap_or(false);
        if !is_mod || expected.contains(&lower) {
            continue;
        }
        let mut ok = false;
        for i in 0..5 {
            if std::fs::remove_file(&path).is_ok() {
                ok = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(120 * (i + 1)));
        }
        if ok {
            tracing::info!("Mod hors distribution supprimé : {name}");
            removed.push(name);
        } else {
            failed.push(name);
        }
    }
    if !failed.is_empty() {
        return Err(AppError::new(
            "mods-locked",
            tr!("Dossier mods bloqué", "Mods folder locked"),
            tr!(
                "Ces fichiers n'ont pas pu être retirés du dossier mods : {}. Fermez Minecraft (ou tout programme qui les utilise) puis réessayez.",
                "These files couldn't be removed from the mods folder: {}. Close Minecraft (or any program using them), then try again.",
                failed.join(", ")
            ),
        ));
    }
    Ok(removed)
}

/// Supprime l'ancien dossier de mods de l'ancien launcher une fois tout récupéré.
pub fn drop_legacy_modstore(modstore: &Path) {
    if modstore.is_dir() {
        match std::fs::remove_dir_all(modstore) {
            Ok(()) => tracing::info!("Ancien dossier modstore supprimé"),
            Err(e) => tracing::warn!("Ancien dossier modstore non supprimé : {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_only_foreign_mods() {
        let dir = std::env::temp_dir().join(format!("lc-mods-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for f in ["Keep.jar", "cheat.jar", "old.jar.disabled", "notes.txt", "x.jar.lcpart"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let expected: HashSet<String> = ["keep.jar".to_string()].into_iter().collect();
        let mut removed = clean_mods_dir(&dir, &expected).unwrap();
        removed.sort();
        assert_eq!(removed, vec!["cheat.jar", "old.jar.disabled", "x.jar.lcpart"]);
        assert!(dir.join("Keep.jar").exists());
        assert!(dir.join("notes.txt").exists());
        assert!(dir.join("sub").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
