//! Mini launcher : petite fenêtre affichée au démarrage. Elle vérifie s'il existe une nouvelle
//! version du launcher ; si oui, elle la télécharge et l'installe, puis le launcher redémarre
//! tout seul à jour. Sinon (ou hors ligne), elle ouvre le launcher.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindowBuilder};

use crate::state::AppState;
use crate::updater;

/// Le launcher principal a déjà été ouvert (évite de l'ouvrir deux fois).
static MAIN_OPENED: AtomicBool = AtomicBool::new(false);
/// Une installation de mise à jour est en cours : on n'ouvre pas le launcher.
static INSTALLING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    /// « checking », « downloading », « installing », « opening ».
    step: &'static str,
    version: Option<String>,
    done: u64,
    total: u64,
}

fn status(app: &AppHandle, step: &'static str, version: Option<String>, done: u64, total: u64) {
    let _ = app.emit("bootstrap://status", Status { step, version, done, total });
}

/// Ouvre la fenêtre principale du launcher (définie dans tauri.conf.json avec create: false).
pub fn open_main(app: &AppHandle) {
    if INSTALLING.load(Ordering::SeqCst) || MAIN_OPENED.swap(true, Ordering::SeqCst) {
        return;
    }
    let app2 = app.clone();
    // La création d'une fenêtre doit se faire sur le fil principal.
    let _ = app.run_on_main_thread(move || {
        if app2.get_webview_window("main").is_some() {
            return;
        }
        let Some(cfg) = app2.config().app.windows.iter().find(|w| w.label == "main").cloned() else {
            tracing::error!("Fenêtre principale absente de la configuration");
            return;
        };
        match WebviewWindowBuilder::from_config(&app2, &cfg).and_then(|b| b.build()) {
            Ok(_) => tracing::info!("Launcher ouvert"),
            Err(e) => tracing::error!("Ouverture du launcher impossible : {e}"),
        }
    });
}

/// La mise à jour automatique est-elle possible sur ce système ?
fn can_auto_install() -> bool {
    if std::env::var_os("LUNARCRAFT_NO_UPDATE").is_some() {
        return false;
    }
    if cfg!(debug_assertions) {
        return std::env::var_os("LUNARCRAFT_TEST_UPDATE").is_some();
    }
    if cfg!(target_os = "windows") {
        return true;
    }
    // Linux : uniquement la version AppImage (le fichier est remplacé).
    cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_some()
}

/// Appelé par la fenêtre du mini launcher une fois affichée.
#[tauri::command]
pub async fn bootstrap(app: AppHandle) -> Result<(), ()> {
    let state = app.state::<AppState>();
    if !can_auto_install() {
        open_main(&app);
        return Ok(());
    }
    status(&app, "checking", None, 0, 0);
    let pre = state.config.lock().settings.launcher.allow_prerelease;
    let found = tokio::time::timeout(Duration::from_secs(10), updater::check(&state.http, pre)).await;
    let info = match found {
        Ok(Ok(Some(info))) => info,
        Ok(Ok(None)) => {
            tracing::info!("Launcher à jour");
            open_main(&app);
            return Ok(());
        }
        Ok(Err(e)) => {
            tracing::warn!("Vérification des mises à jour impossible : {e}");
            open_main(&app);
            return Ok(());
        }
        Err(_) => {
            tracing::warn!("Vérification des mises à jour trop longue, on continue");
            open_main(&app);
            return Ok(());
        }
    };

    tracing::info!("Mise à jour {} trouvée, installation automatique", info.version);
    *state.update.lock() = Some(info.clone());
    INSTALLING.store(true, Ordering::SeqCst);
    let version = Some(info.version.clone());
    status(&app, "downloading", version.clone(), 0, info.size);
    let app2 = app.clone();
    let v2 = version.clone();
    let result = async {
        let path = updater::download(&state.http, &info, move |done, total| {
            status(&app2, "downloading", v2.clone(), done, total);
        })
        .await?;
        status(&app, "installing", version.clone(), 0, 0);
        if cfg!(debug_assertions) {
            // Test : on vérifie le téléchargement sans rien installer.
            tracing::info!("TEST : mise à jour téléchargée et vérifiée ({}), installation ignorée", path.display());
            return Err(crate::error::AppError::other("Test", "installation ignorée en développement"));
        }
        updater::install(&path)
    }
    .await;
    match result {
        Ok(()) => {
            tokio::time::sleep(Duration::from_millis(600)).await;
            app.exit(0);
        }
        Err(e) => {
            // Échec : on ouvre quand même le launcher, qui proposera la mise à jour.
            tracing::error!("Mise à jour automatique échouée : {e}");
            INSTALLING.store(false, Ordering::SeqCst);
            status(&app, "opening", version, 0, 0);
            open_main(&app);
        }
    }
    Ok(())
}

/// Filet de sécurité : quoi qu'il arrive, le launcher s'ouvre au bout de 40 s
/// (sauf pendant l'installation d'une mise à jour).
pub fn spawn_failsafe(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(3)).await;
        if let Some(w) = app.get_webview_window("updater") {
            if !w.is_visible().unwrap_or(true) {
                let _ = w.show();
            }
        }
        tokio::time::sleep(Duration::from_secs(37)).await;
        if !INSTALLING.load(Ordering::SeqCst) {
            open_main(&app);
        }
    });
}

/// Le launcher principal est affiché : on ferme le mini launcher.
pub fn close_updater(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("updater") {
        let _ = w.close();
    }
}
