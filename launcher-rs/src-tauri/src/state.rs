use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use tokio_util::sync::CancellationToken;

use crate::config::Config;
use crate::distro::{self, Distribution};
use crate::download::FileIndex;
use crate::error::AppResult;
use crate::launch::GameHandle;
use crate::updater::UpdateInfo;

pub struct AppState {
    pub config: Mutex<Config>,
    pub http: reqwest::Client,
    pub index: Arc<FileIndex>,
    /// Lancement en cours de préparation (annulable).
    pub launch: Mutex<Option<CancellationToken>>,
    /// Parties en cours, par compte (plusieurs comptes peuvent jouer en même temps).
    pub games: Mutex<HashMap<String, GameHandle>>,
    distro: tokio::sync::Mutex<Option<(Distribution, bool)>>,
    pub update: Mutex<Option<UpdateInfo>>,
    /// Connexion Microsoft en cours (une seule fenêtre à la fois).
    pub login_open: Mutex<bool>,
}

impl AppState {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .user_agent(concat!("LunarCraftLauncher/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(std::time::Duration::from_secs(15))
            .pool_max_idle_per_host(16)
            .build()
            .expect("client HTTP");
        Self {
            config: Mutex::new(Config::load()),
            http,
            index: FileIndex::load(),
            launch: Mutex::new(None),
            games: Mutex::new(HashMap::new()),
            distro: tokio::sync::Mutex::new(None),
            update: Mutex::new(None),
            login_open: Mutex::new(false),
        }
    }

    /// Distribution du serveur ; `refresh` force une nouvelle lecture en ligne.
    pub async fn distribution(&self, refresh: bool) -> AppResult<Distribution> {
        let mut slot = self.distro.lock().await;
        if let Some((d, offline)) = slot.as_ref() {
            if !refresh && !offline {
                return Ok(d.clone());
            }
        }
        match distro::fetch(&self.http).await {
            Ok((d, offline)) => {
                *slot = Some((d.clone(), offline));
                Ok(d)
            }
            Err(e) => match slot.as_ref() {
                Some((d, _)) => Ok(d.clone()),
                None => Err(e),
            },
        }
    }

    pub fn is_offline(&self) -> bool {
        self.distro.try_lock().ok().and_then(|s| s.as_ref().map(|(_, o)| *o)).unwrap_or(false)
    }

    pub fn game_running(&self) -> bool {
        !self.games.lock().is_empty()
    }
}
