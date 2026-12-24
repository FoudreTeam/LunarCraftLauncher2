//! Réinstallation propre : suppression des fichiers du client (le dossier .lunarcraft).
//! Comptes et réglages du launcher sont ailleurs et ne sont pas touchés.

use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};
use crate::paths;

const LAUNCHER_SUBDIRS: &[&str] = &["common", "instances", "runtime"];

#[derive(Debug)]
pub struct Plan {
    pub data_dir: PathBuf,
    #[allow(dead_code)]
    pub whole_folder: bool,
    pub targets: Vec<PathBuf>,
}

fn is_same_or_inside(child: &Path, parent: &Path) -> bool {
    let c = paths::path_key(child);
    let p = paths::path_key(parent);
    let p = p.trim_end_matches('/');
    c == p || c.starts_with(&format!("{p}/"))
}

pub fn plan(data_dir: &Path, launcher_dir: &Path) -> AppResult<Plan> {
    if !data_dir.is_absolute() || data_dir.as_os_str().is_empty() {
        return Err(AppError::other(tr!("Réinstallation impossible", "Reinstall impossible"), tr!("Dossier de données invalide : {}", "Invalid data folder: {}", data_dir.display())));
    }
    let home = dirs::home_dir().unwrap_or_default();
    let is_root = data_dir.parent().is_none();
    if is_root || is_same_or_inside(&home, data_dir) || is_same_or_inside(launcher_dir, data_dir) {
        return Err(AppError::other(
            tr!("Réinstallation impossible", "Reinstall impossible"),
            tr!("Le dossier {} ne peut pas être supprimé sans risque.", "The folder {} can't be deleted safely.", data_dir.display()),
        ));
    }
    let whole_folder = data_dir
        .file_name()
        .map(|n| n.to_string_lossy().eq_ignore_ascii_case(".lunarcraft"))
        .unwrap_or(false)
        || paths::path_key(data_dir) == paths::path_key(&paths::default_data_dir());
    let mut targets: Vec<PathBuf> = if whole_folder {
        vec![data_dir.to_path_buf()]
    } else {
        LAUNCHER_SUBDIRS.iter().map(|d| data_dir.join(d)).collect()
    };
    targets.push(launcher_dir.join("file-index.json"));
    Ok(Plan { data_dir: data_dir.to_path_buf(), whole_folder, targets })
}

/// Supprime les cibles ; renvoie celles qui n'ont pas pu l'être (fichier ouvert ailleurs).
pub fn run(plan: &Plan) -> Vec<PathBuf> {
    let mut failed = Vec::new();
    for target in &plan.targets {
        for i in 0..8 {
            let res = if target.is_dir() { std::fs::remove_dir_all(target) } else { std::fs::remove_file(target) };
            if res.is_ok() || !target.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(250 * (i + 1)));
        }
        if target.exists() {
            failed.push(target.clone());
        }
    }
    for i in 0..10 {
        if std::fs::create_dir_all(&plan.data_dir).is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200 * (i + 1)));
    }
    failed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_safely() {
        let home = dirs::home_dir().unwrap();
        let launcher = home.join("AppData/LunarCraft Launcher");
        let p = plan(&home.join("AppData/.lunarcraft"), &launcher).unwrap();
        assert!(p.whole_folder);
        let p = plan(&home.join("Jeux"), &launcher).unwrap();
        assert!(!p.whole_folder);
        assert_eq!(p.targets.len(), 4);
        assert!(plan(&home, &launcher).is_err());
        assert!(plan(home.parent().unwrap(), &launcher).is_err());
        assert!(plan(&home.join("AppData"), &launcher).is_err());
        assert!(plan(Path::new("relatif/.lunarcraft"), &launcher).is_err());
    }
}
