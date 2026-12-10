//! Emplacements des fichiers du launcher et du jeu.
//!
//! Les dossiers sont les mêmes que ceux de l'ancien launcher (Electron), pour que
//! les comptes, réglages et fichiers déjà téléchargés soient réutilisés.

use std::path::{Component, Path, PathBuf};

/// Dossier du launcher (réglages, comptes, journaux). Identique au dossier
/// « userData » de l'ancien launcher : %APPDATA%\LunarCraft Launcher sous Windows.
pub fn launcher_dir() -> PathBuf {
    // Dossier de test (développement) : LUNARCRAFT_LAUNCHER_DIR.
    if let Some(dir) = std::env::var_os("LUNARCRAFT_LAUNCHER_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    dirs::config_dir()
        .unwrap_or_else(|| std::env::temp_dir())
        .join("LunarCraft Launcher")
}

/// Dossier de données du jeu par défaut : %APPDATA%\.lunarcraft sous Windows.
pub fn default_data_dir() -> PathBuf {
    #[cfg(target_os = "linux")]
    let base = dirs::home_dir();
    #[cfg(not(target_os = "linux"))]
    let base = dirs::data_dir();
    base.unwrap_or_else(|| std::env::temp_dir()).join(".lunarcraft")
}

#[derive(Debug, Clone)]
pub struct GamePaths {
    pub data: PathBuf,
    pub common: PathBuf,
    pub libraries: PathBuf,
    pub assets: PathBuf,
    pub versions: PathBuf,
    pub runtime: PathBuf,
    pub instances: PathBuf,
}

impl GamePaths {
    pub fn new(data: PathBuf) -> Self {
        let common = data.join("common");
        Self {
            libraries: common.join("libraries"),
            assets: common.join("assets"),
            versions: common.join("versions"),
            common,
            runtime: data.join("runtime"),
            instances: data.join("instances"),
            data,
        }
    }

    pub fn instance(&self, server_id: &str) -> PathBuf {
        self.instances.join(server_id)
    }

    /// Ancien emplacement des mods (launcher Electron), récupéré pour éviter de les retélécharger.
    pub fn legacy_modstore(&self) -> PathBuf {
        self.common.join("modstore")
    }
}

/// Joint un chemin relatif venant de la distribution à un dossier de base, sans jamais
/// en sortir (« .. », chemins absolus et lettres de lecteur sont refusés).
pub fn safe_join(base: &Path, relative: &str) -> Option<PathBuf> {
    let cleaned = relative.replace('\\', "/");
    let mut out = base.to_path_buf();
    let mut pushed = false;
    for part in cleaned.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        let p = Path::new(part);
        match p.components().next() {
            Some(Component::Normal(_)) if p.components().count() == 1 => {
                if part.contains(':') {
                    return None;
                }
                out.push(part);
                pushed = true;
            }
            _ => return None,
        }
    }
    if pushed {
        Some(out)
    } else {
        None
    }
}

/// Compare deux chemins en ignorant la casse sous Windows et macOS.
pub fn path_key(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    if cfg!(target_os = "linux") {
        s
    } else {
        s.to_lowercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_join_rejects_escapes() {
        let base = Path::new("/base");
        assert_eq!(safe_join(base, "/kubejs/a.png"), Some(PathBuf::from("/base/kubejs/a.png")));
        assert_eq!(safe_join(base, "config\\x.cfg"), Some(PathBuf::from("/base/config/x.cfg")));
        assert_eq!(safe_join(base, "../evil"), None);
        assert_eq!(safe_join(base, "a/../../evil"), None);
        assert_eq!(safe_join(base, "C:/Windows"), None);
        assert_eq!(safe_join(base, ""), None);
    }
}
