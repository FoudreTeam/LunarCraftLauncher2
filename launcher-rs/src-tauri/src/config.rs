//! Réglages et comptes, enregistrés dans launcher.json (dossier du launcher).
//! Au premier démarrage, les comptes et réglages de l'ancien launcher (config.json)
//! sont importés pour que personne n'ait à se reconnecter.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::paths;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameSettings {
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
    pub auto_connect: bool,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self { width: 1280, height: 720, fullscreen: false, auto_connect: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct JavaSettings {
    pub min_ram_mb: u32,
    pub max_ram_mb: u32,
    /// Java choisi à la main. Vide : Java fourni par le launcher (recommandé).
    pub executable: Option<String>,
    pub jvm_args: Vec<String>,
}

impl Default for JavaSettings {
    fn default() -> Self {
        let max = crate::system::recommended_ram_mb();
        Self { min_ram_mb: 2048.min(max), max_ram_mb: max, executable: None, jvm_args: Vec::new() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LauncherSettings {
    /// Dossier des fichiers du jeu. Vide : dossier par défaut (.lunarcraft).
    pub data_directory: Option<String>,
    /// Réduit le launcher pendant que le jeu tourne.
    pub hide_while_playing: bool,
    pub allow_prerelease: bool,
    /// Animations réduites (machines modestes ou préférence personnelle).
    pub reduced_motion: bool,
    /// Langue de l'interface : « system » (langue du système), « fr » ou « en ».
    pub language: String,
    /// Taille de l'interface (zoom du launcher), de 1.0 à 2.0. S'ajoute à la taille du texte de Windows.
    pub ui_scale: f64,
    /// Interface plus lisible : fonds opaques, contrastes renforcés, pas d'effet de verre.
    pub high_contrast: bool,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            data_directory: None,
            hide_while_playing: true,
            allow_prerelease: false,
            reduced_motion: false,
            language: "system".into(),
            ui_scale: 1.0,
            high_contrast: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub game: GameSettings,
    pub java: JavaSettings,
    pub launcher: LauncherSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub uuid: String,
    pub name: String,
    pub mc_token: String,
    /// Expiration du jeton Minecraft (millisecondes depuis 1970).
    pub mc_expires_at: i64,
    pub ms_access_token: String,
    pub ms_refresh_token: String,
    pub ms_expires_at: i64,
    #[serde(default)]
    pub xuid: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub format: u32,
    pub settings: Settings,
    pub accounts: Vec<Account>,
    pub selected_account: Option<String>,
    /// Mods optionnels : identifiant sans version → activé.
    pub optional_mods: HashMap<String, bool>,
    /// Le jeu a déjà été lancé avec succès au moins une fois.
    pub launched_once: bool,
}

pub const CONFIG_FORMAT: u32 = 1;

impl Config {
    pub fn path() -> PathBuf {
        paths::launcher_dir().join("launcher.json")
    }

    /// Charge launcher.json, ou importe l'ancien config.json, ou crée une configuration neuve.
    pub fn load() -> Self {
        let path = Self::path();
        if let Ok(text) = std::fs::read_to_string(&path) {
            match serde_json::from_str::<Config>(text.trim_start_matches('\u{feff}')) {
                Ok(mut cfg) => {
                    cfg.sanitize();
                    return cfg;
                }
                Err(err) => {
                    tracing::error!("launcher.json illisible ({err}), sauvegarde et réinitialisation");
                    let _ = std::fs::copy(&path, path.with_extension("json.corrompu"));
                }
            }
        }
        let mut cfg = Self::import_legacy(&paths::launcher_dir().join("config.json")).unwrap_or_default();
        cfg.format = CONFIG_FORMAT;
        cfg.sanitize();
        if let Err(err) = cfg.save() {
            tracing::error!("Impossible d'enregistrer la configuration : {err}");
        }
        cfg
    }

    /// Enregistre de façon atomique (fichier temporaire puis renommage).
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &path)
    }

    fn sanitize(&mut self) {
        let j = &mut self.settings.java;
        j.max_ram_mb = j.max_ram_mb.clamp(1024, crate::system::max_allocatable_ram_mb());
        j.min_ram_mb = j.min_ram_mb.clamp(512, j.max_ram_mb);
        if j.executable.as_deref().map(str::trim).unwrap_or("").is_empty() {
            j.executable = None;
        }
        j.jvm_args.retain(|a| !a.trim().is_empty());
        let g = &mut self.settings.game;
        g.width = g.width.clamp(640, 7680);
        g.height = g.height.clamp(480, 4320);
        if self.settings.launcher.data_directory.as_deref().map(str::trim).unwrap_or("").is_empty() {
            self.settings.launcher.data_directory = None;
        }
        let lang = &mut self.settings.launcher.language;
        if !matches!(lang.as_str(), "system" | "fr" | "en") {
            *lang = "system".into();
        }
        let scale = &mut self.settings.launcher.ui_scale;
        *scale = if scale.is_finite() { scale.clamp(1.0, 2.0) } else { 1.0 };
        if let Some(sel) = &self.selected_account {
            if !self.accounts.iter().any(|a| &a.uuid == sel) {
                self.selected_account = None;
            }
        }
        if self.selected_account.is_none() {
            self.selected_account = self.accounts.first().map(|a| a.uuid.clone());
        }
    }

    pub fn data_dir(&self) -> PathBuf {
        self.settings
            .launcher
            .data_directory
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(paths::default_data_dir)
    }

    pub fn game_paths(&self) -> paths::GamePaths {
        paths::GamePaths::new(self.data_dir())
    }

    pub fn selected_account(&self) -> Option<&Account> {
        let sel = self.selected_account.as_ref()?;
        self.accounts.iter().find(|a| &a.uuid == sel)
    }

    pub fn upsert_account(&mut self, account: Account) {
        self.selected_account = Some(account.uuid.clone());
        if let Some(existing) = self.accounts.iter_mut().find(|a| a.uuid == account.uuid) {
            *existing = account;
        } else {
            self.accounts.push(account);
        }
    }

    pub fn remove_account(&mut self, uuid: &str) {
        self.accounts.retain(|a| a.uuid != uuid);
        if self.selected_account.as_deref() == Some(uuid) {
            self.selected_account = self.accounts.first().map(|a| a.uuid.clone());
        }
    }

    /// Importe les comptes Microsoft et les réglages de l'ancien launcher Electron.
    fn import_legacy(path: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(path).ok()?;
        let old: Value = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("Ancienne configuration illisible : {e}");
                return None;
            }
        };
        let mut cfg = Config::default();

        if let Some(db) = old.get("authenticationDatabase").and_then(Value::as_object) {
            for acc in db.values() {
                if acc.get("type").and_then(Value::as_str) != Some("microsoft") {
                    continue;
                }
                let ms = acc.get("microsoft");
                let s = |v: Option<&Value>| v.and_then(Value::as_str).unwrap_or("").to_string();
                let i = |v: Option<&Value>| v.and_then(Value::as_i64).unwrap_or(0);
                let account = Account {
                    uuid: s(acc.get("uuid")),
                    name: s(acc.get("displayName")),
                    mc_token: s(acc.get("accessToken")),
                    mc_expires_at: i(acc.get("expiresAt")),
                    ms_access_token: s(ms.and_then(|m| m.get("access_token"))),
                    ms_refresh_token: s(ms.and_then(|m| m.get("refresh_token"))),
                    ms_expires_at: i(ms.and_then(|m| m.get("expires_at"))),
                    xuid: None,
                };
                if !account.uuid.is_empty() && !account.ms_refresh_token.is_empty() {
                    cfg.accounts.push(account);
                }
            }
            cfg.selected_account = old.get("selectedAccount").and_then(Value::as_str).map(String::from);
        }

        if let Some(game) = old.pointer("/settings/game") {
            let g = &mut cfg.settings.game;
            if let Some(v) = game.get("resWidth").and_then(Value::as_u64) {
                g.width = v as u32;
            }
            if let Some(v) = game.get("resHeight").and_then(Value::as_u64) {
                g.height = v as u32;
            }
            if let Some(v) = game.get("fullscreen").and_then(Value::as_bool) {
                g.fullscreen = v;
            }
            if let Some(v) = game.get("autoConnect").and_then(Value::as_bool) {
                g.auto_connect = v;
            }
        }
        if let Some(dir) = old.pointer("/settings/launcher/dataDirectory").and_then(Value::as_str) {
            if !paths::path_key(Path::new(dir)).eq(&paths::path_key(&paths::default_data_dir())) {
                cfg.settings.launcher.data_directory = Some(dir.to_string());
            }
        }
        if let Some(v) = old.pointer("/settings/launcher/allowPrerelease").and_then(Value::as_bool) {
            cfg.settings.launcher.allow_prerelease = v;
        }

        // Mémoire et arguments Java du serveur LunarCraft (on garde le Java fourni par le launcher).
        if let Some(java) = old.get("javaConfig").and_then(Value::as_object).and_then(|m| m.values().next()) {
            if let Some(mb) = java.get("maxRAM").and_then(Value::as_str).and_then(parse_ram) {
                cfg.settings.java.max_ram_mb = mb;
            }
            if let Some(mb) = java.get("minRAM").and_then(Value::as_str).and_then(parse_ram) {
                cfg.settings.java.min_ram_mb = mb;
            }
            if let Some(args) = java.get("jvmOptions").and_then(Value::as_array) {
                cfg.settings.java.jvm_args = args.iter().filter_map(|a| a.as_str().map(String::from)).collect();
            }
        }

        // Mods optionnels désactivés.
        if let Some(list) = old.get("modConfigurations").and_then(Value::as_array) {
            for server in list {
                if let Some(mods) = server.get("mods").and_then(Value::as_object) {
                    for (id, v) in mods {
                        let enabled = match v {
                            Value::Bool(b) => *b,
                            Value::Object(o) => o.get("value").and_then(Value::as_bool).unwrap_or(true),
                            _ => true,
                        };
                        cfg.optional_mods.insert(id.clone(), enabled);
                    }
                }
            }
        }
        tracing::info!("Configuration de l'ancien launcher importée ({} compte(s))", cfg.accounts.len());
        Some(cfg)
    }
}

/// « 6G » → 6144, « 4096M » → 4096.
fn parse_ram(s: &str) -> Option<u32> {
    let s = s.trim().to_uppercase();
    let (num, unit) = s.split_at(s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len()));
    let n: u32 = num.parse().ok()?;
    match unit {
        "G" | "GB" => Some(n * 1024),
        "M" | "MB" | "" => Some(n),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ram_parsing() {
        assert_eq!(parse_ram("6G"), Some(6144));
        assert_eq!(parse_ram("4096M"), Some(4096));
        assert_eq!(parse_ram("x"), None);
    }

    #[test]
    fn imports_legacy_config() {
        let dir = std::env::temp_dir().join(format!("lc-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("config.json");
        std::fs::write(
            &p,
            r#"{"settings":{"game":{"resWidth":1600,"resHeight":900,"fullscreen":true,"autoConnect":false},"launcher":{"allowPrerelease":false,"dataDirectory":"D:\\Jeux\\lc"}},
            "selectedAccount":"abc","authenticationDatabase":{"abc":{"type":"microsoft","accessToken":"mc","username":"Steve","uuid":"abc","displayName":"Steve","expiresAt":5,
            "microsoft":{"access_token":"ms","refresh_token":"rt","expires_at":6}},"old":{"type":"mojang","uuid":"old"}},
            "modConfigurations":[{"id":"LunarCraft-live","mods":{"dev.tr7zw:notenoughanimations":false,"x:y":{"value":true}}}],
            "javaConfig":{"LunarCraft-live":{"minRAM":"3G","maxRAM":"6G","executable":"C:\\java.exe","jvmOptions":["-XX:+UseG1GC"]}}}"#,
        )
        .unwrap();
        let cfg = Config::import_legacy(&p).unwrap();
        assert_eq!(cfg.accounts.len(), 1);
        assert_eq!(cfg.accounts[0].ms_refresh_token, "rt");
        assert_eq!(cfg.selected_account.as_deref(), Some("abc"));
        assert_eq!(cfg.settings.game.width, 1600);
        assert!(!cfg.settings.game.auto_connect);
        assert_eq!(cfg.settings.java.max_ram_mb, 6144);
        assert_eq!(cfg.settings.java.executable, None);
        assert_eq!(cfg.optional_mods.get("dev.tr7zw:notenoughanimations"), Some(&false));
        assert_eq!(cfg.settings.launcher.data_directory.as_deref(), Some("D:\\Jeux\\lc"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
