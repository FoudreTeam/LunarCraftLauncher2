//! LunarCraft Launcher : moteur en Rust, interface web légère (Tauri).

#[macro_use]
mod i18n;

mod auth;
mod bootstrap;
mod config;
mod distro;
mod download;
mod error;
mod java;
mod launch;
mod maven;
mod mods;
mod mojang;
mod news;
mod paths;
mod reinstall;
mod state;
mod status;
mod system;
mod updater;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tokio_util::sync::CancellationToken;

use crate::config::Settings;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

// ---------------------------------------------------------------------------
// Informations générales.

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: String,
    os: &'static str,
    total_ram_mb: u64,
    max_ram_mb: u32,
    recommended_ram_mb: u32,
    data_dir: String,
    default_data_dir: String,
    launched_once: bool,
    /// Langue du système (ex. « fr-FR »), pour le réglage « Langue du système ».
    system_locale: String,
}

#[tauri::command]
fn app_info(state: State<'_, AppState>) -> AppInfo {
    let cfg = state.config.lock();
    AppInfo {
        version: env!("CARGO_PKG_VERSION").into(),
        os: system::os_name(),
        total_ram_mb: system::total_ram_mb(),
        max_ram_mb: system::max_allocatable_ram_mb(),
        recommended_ram_mb: system::recommended_ram_mb(),
        data_dir: cfg.data_dir().to_string_lossy().into(),
        default_data_dir: paths::default_data_dir().to_string_lossy().into(),
        launched_once: cfg.launched_once,
        system_locale: i18n::system_locale(),
    }
}

/// Langue effective de l'interface (« fr » ou « en »), pour le mini launcher.
#[tauri::command]
fn ui_language(state: State<'_, AppState>) -> &'static str {
    i18n::resolve(&state.config.lock().settings.launcher.language)
}

/// L'interface est dessinée : on affiche la fenêtre (évite le flash blanc au démarrage).
#[tauri::command]
fn window_ready(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
    bootstrap::close_updater(&app);
}

// ---------------------------------------------------------------------------
// Réglages.

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.config.lock().settings.clone()
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, settings: Settings) -> AppResult<Settings> {
    if state.launch.lock().is_some() || state.game_running() {
        // Changer de dossier de données pendant un lancement casserait tout.
        let cfg = state.config.lock();
        if cfg.settings.launcher.data_directory != settings.launcher.data_directory {
            return Err(AppError::other(
                tr!("Réglage refusé", "Setting refused"),
                tr!("Impossible de changer de dossier pendant que le jeu se lance ou tourne.", "The folder can't be changed while the game is launching or running."),
            ));
        }
    }
    let mut cfg = state.config.lock();
    cfg.settings = settings;
    let json = serde_json::to_string(&*cfg).unwrap_or_default();
    // Passage par la sérialisation pour appliquer les mêmes corrections qu'au chargement.
    let mut fixed: config::Config = serde_json::from_str(&json).unwrap_or_default();
    std::mem::swap(&mut *cfg, &mut fixed);
    i18n::apply(&cfg.settings.launcher.language);
    cfg.save().map_err(|e| AppError::io(tr!("Enregistrement des réglages", "Saving settings"), e))?;
    Ok(cfg.settings.clone())
}

// ---------------------------------------------------------------------------
// Comptes.

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AccountSummary {
    uuid: String,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Accounts {
    accounts: Vec<AccountSummary>,
    selected: Option<String>,
}

#[tauri::command]
fn get_accounts(state: State<'_, AppState>) -> Accounts {
    let cfg = state.config.lock();
    Accounts {
        accounts: cfg.accounts.iter().map(|a| AccountSummary { uuid: a.uuid.clone(), name: a.name.clone() }).collect(),
        selected: cfg.selected_account.clone(),
    }
}

#[tauri::command]
fn select_account(state: State<'_, AppState>, uuid: String) -> AppResult<()> {
    let mut cfg = state.config.lock();
    if cfg.accounts.iter().any(|a| a.uuid == uuid) {
        cfg.selected_account = Some(uuid);
        cfg.save().map_err(|e| AppError::io(tr!("Enregistrement", "Saving"), e))?;
    }
    Ok(())
}

#[tauri::command]
fn remove_account(state: State<'_, AppState>, uuid: String) -> AppResult<()> {
    let mut cfg = state.config.lock();
    cfg.remove_account(&uuid);
    cfg.save().map_err(|e| AppError::io(tr!("Enregistrement", "Saving"), e))
}

/// Ouvre la fenêtre de connexion Microsoft puis récupère le compte Minecraft.
#[tauri::command]
async fn login(app: AppHandle, state: State<'_, AppState>) -> AppResult<AccountSummary> {
    {
        let mut open = state.login_open.lock();
        if *open {
            if let Some(w) = app.get_webview_window("msauth") {
                let _ = w.set_focus();
            }
            return Err(AppError::new("login-open", tr!("Connexion en cours", "Sign-in in progress"), tr!("La fenêtre de connexion est déjà ouverte.", "The sign-in window is already open.")));
        }
        *open = true;
    }
    let result = login_inner(&app, &state).await;
    *state.login_open.lock() = false;
    result
}

async fn login_inner(app: &AppHandle, state: &AppState) -> AppResult<AccountSummary> {
    type Reply = AppResult<String>;
    let (tx, rx) = tokio::sync::oneshot::channel::<Reply>();
    let tx = Arc::new(Mutex::new(Some(tx)));
    let send = {
        let tx = tx.clone();
        move |r: Reply| {
            if let Some(t) = tx.lock().take() {
                let _ = t.send(r);
            }
        }
    };

    let url: url::Url = auth::login_url().parse().map_err(|_| AppError::other(tr!("Connexion", "Sign-in"), tr!("Adresse invalide", "Invalid address")))?;
    let send_nav = send.clone();
    let parent = app.get_webview_window("main");
    let mut builder = WebviewWindowBuilder::new(app, "msauth", WebviewUrl::External(url))
        .title(tr!("Connexion à votre compte Microsoft", "Sign in to your Microsoft account"))
        .inner_size(520.0, 680.0)
        .resizable(false)
        .center()
        .on_navigation(move |u| {
            if u.as_str().starts_with(auth::REDIRECT_URI) {
                let mut code = None;
                let mut error = None;
                for (k, v) in u.query_pairs() {
                    match k.as_ref() {
                        "code" => code = Some(v.to_string()),
                        "error_description" => error = Some(v.to_string()),
                        "error" if error.is_none() => error = Some(v.to_string()),
                        _ => {}
                    }
                }
                send_nav(match (code, error) {
                    (Some(c), _) => Ok(c),
                    (None, Some(e)) if e.contains("access_denied") || e.contains("cancel") => {
                        Err(AppError::new("login-cancelled", tr!("Connexion annulée", "Sign-in cancelled"), tr!("La connexion a été annulée.", "The sign-in was cancelled.")))
                    }
                    (None, e) => Err(AppError::new("auth-invalid", tr!("Connexion refusée", "Sign-in refused"), e.unwrap_or_default())),
                });
                return false;
            }
            true
        });
    if let Some(p) = &parent {
        builder = builder.parent(p).map_err(|e| AppError::other(tr!("Connexion", "Sign-in"), e.to_string()))?;
    }
    let win = builder.build().map_err(|e| AppError::other(tr!("Connexion", "Sign-in"), tr!("Fenêtre de connexion impossible : {e}", "Couldn't open the sign-in window: {e}")))?;
    {
        let send_close = send.clone();
        win.on_window_event(move |e| {
            if matches!(e, tauri::WindowEvent::Destroyed) {
                send_close(Err(AppError::new("login-cancelled", tr!("Connexion annulée", "Sign-in cancelled"), tr!("La fenêtre de connexion a été fermée.", "The sign-in window was closed."))));
            }
        });
    }

    let code = rx
        .await
        .unwrap_or_else(|_| Err(AppError::new("login-cancelled", tr!("Connexion annulée", "Sign-in cancelled"), tr!("La fenêtre de connexion a été fermée.", "The sign-in window was closed."))));
    let _ = win.destroy();
    let code = code?;

    let _ = app.emit("auth://begin", ());
    let app2 = app.clone();
    let on_step = move |e: auth::StepEvent| {
        let _ = app2.emit("auth://step", e);
    };
    let account = auth::login_with_code(&state.http, code, &on_step).await.map_err(auth::AuthFailure::into_error)?;
    let summary = AccountSummary { uuid: account.uuid.clone(), name: account.name.clone() };
    let mut cfg = state.config.lock();
    cfg.upsert_account(account);
    cfg.save().map_err(|e| AppError::io(tr!("Enregistrement du compte", "Saving the account"), e))?;
    Ok(summary)
}

/// Vérifie (et renouvelle si besoin) le compte sélectionné, sans lancer le jeu.
#[tauri::command]
async fn validate_account(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    launch::ensure_account(&app, &state).await.map(|_| ())
}

// ---------------------------------------------------------------------------
// Serveur, annonces.

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ServerInfo {
    id: String,
    name: String,
    description: String,
    address: String,
    minecraft_version: String,
    version: String,
    icon: Option<String>,
    optional_mods: Vec<distro::OptionalMod>,
    mod_count: usize,
    offline: bool,
}

#[tauri::command]
async fn server_info(state: State<'_, AppState>, refresh: bool) -> AppResult<ServerInfo> {
    let d = state.distribution(refresh).await?;
    let s = d.main_server().ok_or_else(|| AppError::other("Distribution", tr!("Aucun serveur.", "No server.")))?;
    let optional = state.config.lock().optional_mods.clone();
    Ok(ServerInfo {
        id: s.id.clone(),
        name: s.name.clone(),
        description: s.description.clone(),
        address: s.address.clone(),
        minecraft_version: s.minecraft_version.clone(),
        version: s.version.clone(),
        icon: s.icon.clone(),
        optional_mods: distro::optional_mods(s, &optional),
        mod_count: s.modules.iter().filter(|m| m.is_mod()).count(),
        offline: state.is_offline(),
    })
}

#[tauri::command]
fn set_optional_mod(state: State<'_, AppState>, key: String, enabled: bool) -> AppResult<()> {
    let mut cfg = state.config.lock();
    cfg.optional_mods.insert(key, enabled);
    cfg.save().map_err(|e| AppError::io(tr!("Enregistrement", "Saving"), e))
}

#[tauri::command]
async fn server_status(state: State<'_, AppState>) -> AppResult<status::ServerStatus> {
    let d = state.distribution(false).await?;
    let s = d.main_server().ok_or_else(|| AppError::other("Distribution", tr!("Aucun serveur.", "No server.")))?;
    let (host, port) = s.host_port();
    Ok(status::ping(&host, port).await)
}

#[tauri::command]
async fn get_news(state: State<'_, AppState>) -> AppResult<Vec<news::NewsItem>> {
    let d = state.distribution(false).await?;
    match d.rss {
        Some(url) if !url.is_empty() => news::fetch(&state.http, &url).await,
        _ => Ok(Vec::new()),
    }
}

// ---------------------------------------------------------------------------
// Lancement.

#[tauri::command]
async fn launch_game(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    let token = {
        let mut slot = state.launch.lock();
        if slot.is_some() {
            return Err(AppError::new("launch-running", tr!("Lancement en cours", "Launch in progress"), tr!("Le jeu est déjà en train de se lancer.", "The game is already launching.")));
        }
        let t = CancellationToken::new();
        *slot = Some(t.clone());
        t
    };
    let result = launch::run(app.clone(), token).await;
    *state.launch.lock() = None;
    if let Err(e) = &result {
        if !e.is_cancelled() {
            tracing::error!("Lancement échoué : {e}");
        }
    }
    result
}

#[tauri::command]
fn cancel_launch(state: State<'_, AppState>) {
    if let Some(t) = state.launch.lock().as_ref() {
        t.cancel();
    }
}

#[tauri::command]
fn game_log(state: State<'_, AppState>, uuid: String) -> Vec<String> {
    state.games.lock().get(&uuid).map(|g| g.log.lock().iter().cloned().collect()).unwrap_or_default()
}

/// Comptes actuellement en jeu.
#[tauri::command]
fn running_games(state: State<'_, AppState>) -> Vec<String> {
    state.games.lock().keys().cloned().collect()
}

// ---------------------------------------------------------------------------
// Dossiers, liens.

fn open_path(path: &Path) -> AppResult<()> {
    if !path.exists() {
        let _ = std::fs::create_dir_all(path);
    }
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(|e| AppError::other(tr!("Ouverture impossible", "Couldn't open"), e.to_string()))
}

#[tauri::command]
async fn open_folder(state: State<'_, AppState>, kind: String) -> AppResult<()> {
    let gp = state.config.lock().game_paths();
    let server_id = state
        .distribution(false)
        .await
        .ok()
        .and_then(|d| d.main_server().map(|s| s.id.clone()))
        .unwrap_or_else(|| "LunarCraft-live".into());
    let instance = gp.instance(&server_id);
    let path: PathBuf = match kind.as_str() {
        "data" => gp.data.clone(),
        "instance" => instance,
        "mods" => instance.join("mods"),
        "screenshots" => instance.join("screenshots"),
        "logs" => instance.join("logs"),
        "crash" => instance.join("crash-reports"),
        "launcher" => paths::launcher_dir().join("logs"),
        _ => return Err(AppError::other(tr!("Dossier inconnu", "Unknown folder"), kind)),
    };
    open_path(&path)
}

/// Ouvre un rapport de plantage (uniquement dans le dossier crash-reports du jeu).
#[tauri::command]
async fn open_crash_report(state: State<'_, AppState>, path: String) -> AppResult<()> {
    let gp = state.config.lock().game_paths();
    let p = PathBuf::from(&path);
    let inside = p
        .parent()
        .map(|d| d.file_name().map(|n| n == "crash-reports").unwrap_or(false) && paths::path_key(d).starts_with(&paths::path_key(&gp.instances)))
        .unwrap_or(false);
    if !inside || !p.is_file() {
        return Err(AppError::other(tr!("Ouverture impossible", "Couldn't open"), tr!("Rapport introuvable.", "Report not found.")));
    }
    open_path(&p)
}

#[tauri::command]
fn open_url(url: String) -> AppResult<()> {
    let parsed: url::Url = url.parse().map_err(|_| AppError::other(tr!("Lien invalide", "Invalid link"), url.clone()))?;
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return Err(AppError::other(tr!("Lien refusé", "Link refused"), url));
    }
    tauri_plugin_opener::open_url(parsed.as_str(), None::<&str>).map_err(|e| AppError::other(tr!("Ouverture impossible", "Couldn't open"), e.to_string()))
}

// ---------------------------------------------------------------------------
// Maintenance.

#[tauri::command]
async fn clean_reinstall(state: State<'_, AppState>) -> AppResult<()> {
    if state.game_running() {
        return Err(AppError::new("game-running", tr!("Jeu en cours", "Game running"), tr!("Fermez Minecraft avant de réinstaller le client.", "Close Minecraft before reinstalling the client.")));
    }
    if state.launch.lock().is_some() {
        return Err(AppError::new("launch-running", tr!("Lancement en cours", "Launch in progress"), tr!("Attendez la fin du lancement (ou annulez-le).", "Wait for the launch to finish (or cancel it).")));
    }
    let data = state.config.lock().data_dir();
    let plan = reinstall::plan(&data, &paths::launcher_dir())?;
    tracing::info!("Réinstallation propre : {:?}", plan.targets);
    state.index.clear();
    let failed = tokio::task::spawn_blocking(move || reinstall::run(&plan))
        .await
        .map_err(|e| AppError::other(tr!("Réinstallation", "Reinstall"), e.to_string()))?;
    state.index.clear();
    state.index.save();
    if !failed.is_empty() {
        return Err(AppError::new(
            "reinstall-locked",
            tr!("Réinstallation incomplète", "Reinstall incomplete"),
            tr!(
                "Certains fichiers n'ont pas pu être supprimés (ils sont sûrement ouverts par un autre programme) :\n{}",
                "Some files couldn't be deleted (they're probably open in another program):\n{}",
                failed.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n")
            ),
        ));
    }
    Ok(())
}

/// Oublie les empreintes mémorisées : le prochain lancement relit et vérifie chaque fichier.
#[tauri::command]
fn deep_verify(state: State<'_, AppState>) {
    state.index.clear();
    state.index.save();
}

// ---------------------------------------------------------------------------
// Mises à jour du launcher.

#[tauri::command]
async fn check_update(state: State<'_, AppState>) -> AppResult<Option<updater::UpdateInfo>> {
    let pre = state.config.lock().settings.launcher.allow_prerelease;
    let info = updater::check(&state.http, pre).await?;
    *state.update.lock() = info.clone();
    Ok(info)
}

#[tauri::command]
async fn install_update(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    if state.game_running() || state.launch.lock().is_some() {
        return Err(AppError::other(tr!("Mise à jour", "Update"), tr!("Attendez la fin du lancement ou de la partie.", "Wait until the launch or the game is over.")));
    }
    let info = state
        .update
        .lock()
        .clone()
        .ok_or_else(|| AppError::other(tr!("Mise à jour", "Update"), tr!("Aucune mise à jour disponible.", "No update available.")))?;
    let app2 = app.clone();
    let path = updater::download(&state.http, &info, move |done, total| {
        let _ = app2.emit("update://progress", (done, total));
    })
    .await?;
    updater::install(&path)?;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    app.exit(0);
    Ok(())
}

// ---------------------------------------------------------------------------

fn init_logging() {
    let dir = paths::launcher_dir().join("logs");
    let _ = std::fs::create_dir_all(&dir);
    let file = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("launcher")
        .filename_suffix("log")
        .max_log_files(7)
        .build(&dir);
    let filter = tracing_subscriber::EnvFilter::try_from_env("LUNARCRAFT_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,lunarcraft_launcher_lib=debug"));
    let builder = tracing_subscriber::fmt().with_env_filter(filter).with_ansi(false);
    match file {
        Ok(appender) => {
            let (writer, guard) = tracing_appender::non_blocking(appender);
            Box::leak(Box::new(guard));
            let _ = builder.with_writer(writer).try_init();
        }
        Err(_) => {
            let _ = builder.try_init();
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_logging();
    tracing::info!("LunarCraft Launcher {} démarré", env!("CARGO_PKG_VERSION"));

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main").or_else(|| app.get_webview_window("updater")) {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::new())
        .setup(|app| {
            i18n::apply(&app.state::<AppState>().config.lock().settings.launcher.language);
            // Développement : LUNARCRAFT_AUTOLAUNCH=1 lance le jeu sans cliquer (tests de bout en bout).
            #[cfg(debug_assertions)]
            if std::env::var("LUNARCRAFT_AUTOLAUNCH").as_deref() == Ok("1") {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(4)).await;
                    let st = handle.state::<AppState>();
                    let token = CancellationToken::new();
                    *st.launch.lock() = Some(token.clone());
                    let res = launch::run(handle.clone(), token).await;
                    *st.launch.lock() = None;
                    match res {
                        Ok(()) => tracing::info!("AUTOLAUNCH: jeu lancé"),
                        Err(e) => tracing::error!("AUTOLAUNCH: échec : {e}"),
                    }
                });
            }
            // Le mini launcher (fenêtre « updater ») s'ouvre en premier ; filet de sécurité
            // pour que le launcher s'affiche quoi qu'il arrive.
            bootstrap::spawn_failsafe(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            ui_language,
            window_ready,
            bootstrap::bootstrap,
            get_settings,
            save_settings,
            get_accounts,
            select_account,
            remove_account,
            login,
            validate_account,
            server_info,
            set_optional_mod,
            server_status,
            get_news,
            launch_game,
            cancel_launch,
            game_log,
            running_games,
            open_folder,
            open_crash_report,
            open_url,
            clean_reinstall,
            deep_verify,
            check_update,
            install_update,
        ])
        .run(tauri::generate_context!())
        .expect("erreur au démarrage du launcher");
}
