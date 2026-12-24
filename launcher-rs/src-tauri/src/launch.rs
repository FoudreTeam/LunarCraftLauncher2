//! Préparation et lancement du jeu.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use parking_lot::Mutex;
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio_util::sync::CancellationToken;

use crate::config::{Account, Settings};
use crate::distro::{self, Server};
use crate::download::{self, DlProgress};
use crate::error::{AppError, AppResult};
use crate::mojang::{self, Features};
use crate::paths::GamePaths;
use crate::state::AppState;
use crate::{auth, java, mods, system};

pub const LAUNCHER_NAME: &str = "LunarCraftLauncher";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchProgress {
    pub phase: &'static str,
    pub label: String,
    pub detail: String,
    /// Avancement global, de 0 à 100.
    pub percent: f64,
    pub download: Option<DlProgress>,
}

fn emit(app: &AppHandle, phase: &'static str, label: &str, detail: &str, percent: f64, dl: Option<DlProgress>) {
    let _ = app.emit(
        "launch://progress",
        LaunchProgress { phase, label: label.into(), detail: detail.into(), percent, download: dl },
    );
}

fn check(cancel: &CancellationToken) -> AppResult<()> {
    if cancel.is_cancelled() {
        Err(AppError::cancelled())
    } else {
        Ok(())
    }
}

/// Tout le parcours « Jouer » : compte, fichiers, Java, mods, lancement.
pub async fn run(app: AppHandle, cancel: CancellationToken) -> AppResult<()> {
    let state = app.state::<AppState>();
    let client = state.http.clone();

    // 1. Compte.
    emit(&app, "account", &tr!("Vérification du compte", "Checking your account"), "", 1.0, None);
    let account = ensure_account(&app, &state).await?;
    if state.games.lock().contains_key(&account.uuid) {
        return Err(AppError::new(
            "game-running",
            tr!("Déjà en jeu", "Already playing"),
            tr!(
                "{} est déjà en jeu. Choisissez un autre compte pour lancer une deuxième partie.",
                "{} is already playing. Pick another account to start a second game.",
                account.name
            ),
        ));
    }
    check(&cancel)?;

    // 2. Distribution.
    emit(&app, "distro", &tr!("Récupération des informations du serveur", "Fetching the server information"), "", 4.0, None);
    let distro = state.distribution(true).await?;
    let server = distro
        .main_server()
        .cloned()
        .ok_or_else(|| AppError::other(tr!("Distribution invalide", "Invalid distribution"), tr!("Aucun serveur n'est défini.", "No server is defined.")))?;
    check(&cancel)?;

    let (settings, optional, gp) = {
        let cfg = state.config.lock();
        (cfg.settings.clone(), cfg.optional_mods.clone(), cfg.game_paths())
    };
    create_dir_retry(&gp.instance(&server.id)).await?;

    // 3. Fichiers de Minecraft et du serveur.
    emit(&app, "verify", &tr!("Préparation de Minecraft", "Getting Minecraft ready"), &format!("Minecraft {}", server.minecraft_version), 6.0, None);
    let vanilla = mojang::resolve(&client, &gp, &server.minecraft_version).await?;
    let server_files = distro::resolve_server(&server, &gp, &optional)?;
    check(&cancel)?;

    // 4. Java.
    let major = java::required_major(&vanilla.json);
    let java_path = match settings.java.executable.as_ref().map(PathBuf::from) {
        Some(p) if p.is_file() => p,
        Some(p) => {
            return Err(AppError::new(
                "java-missing",
                tr!("Java introuvable", "Java not found"),
                tr!(
                    "Le Java choisi dans les réglages n'existe plus :\n{}\n\nRemettez « Java fourni par le launcher » dans Réglages > Java.",
                    "The Java chosen in the settings no longer exists:\n{}\n\nSwitch back to “Java provided by the launcher” in Settings > Java.",
                    p.display()
                ),
            ))
        }
        None => {
            emit(&app, "java", &tr!("Préparation de Java {major}", "Getting Java {major} ready"), "", 8.0, None);
            let app2 = app.clone();
            let progress: download::ProgressFn = Arc::new(move |p: DlProgress| {
                let f = if p.total_bytes > 0 { p.done_bytes as f64 / p.total_bytes as f64 } else { 0.0 };
                emit(&app2, "java", &tr!("Téléchargement de Java {major}", "Downloading Java {major}"), "", 8.0 + 7.0 * f, Some(p));
            });
            java::ensure(&client, &gp, major, state.index.clone(), &cancel, progress).await?
        }
    };
    check(&cancel)?;

    // 5. Vérification des fichiers.
    let mut all = vanilla.downloads.clone();
    all.extend(server_files.downloads.iter().cloned());
    let total = all.len();
    emit(&app, "verify", &tr!("Vérification des fichiers", "Checking files"), &format!("0 / {total}"), 15.0, None);
    let app2 = app.clone();
    let todo = download::verify(all, state.index.clone(), false, &cancel, move |done, total| {
        let f = done as f64 / total.max(1) as f64;
        emit(&app2, "verify", &tr!("Vérification des fichiers", "Checking files"), &format!("{done} / {total}"), 15.0 + 15.0 * f, None);
    })
    .await?;
    let todo = mods::reuse_legacy(&server_files, todo, &state.index);
    check(&cancel)?;

    // 6. Téléchargements.
    if !todo.is_empty() {
        let n = todo.len();
        tracing::info!("{n} fichier(s) à télécharger");
        let app2 = app.clone();
        let progress: download::ProgressFn = Arc::new(move |p: DlProgress| {
            let f = if p.total_bytes > 0 { p.done_bytes as f64 / p.total_bytes as f64 } else { 0.0 };
            emit(&app2, "download", &tr!("Téléchargement des fichiers", "Downloading files"), "", 30.0 + 62.0 * f.min(1.0), Some(p));
        });
        download::download_all(&client, todo, state.index.clone(), &cancel, progress).await?;
    }
    check(&cancel)?;

    // 7. Dossier mods : uniquement les mods de la distribution.
    emit(&app, "mods", &tr!("Synchronisation des mods", "Syncing mods"), "", 93.0, None);
    let mods_dir = gp.instance(&server.id).join("mods");
    let removed = mods::clean_mods_dir(&mods_dir, &server_files.expected_mods)?;
    if !removed.is_empty() {
        tracing::info!("{} mod(s) retiré(s) du dossier mods", removed.len());
    }
    mods::drop_legacy_modstore(&gp.legacy_modstore());
    check(&cancel)?;

    // 8. Lancement.
    emit(&app, "start", &tr!("Démarrage de Minecraft", "Starting Minecraft"), "", 97.0, None);
    let forge_json: Option<Value> = match &server_files.forge_manifest {
        Some(p) => Some(
            std::fs::read(p)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .ok_or_else(|| AppError::other(
                    tr!("Forge abîmé", "Forge is damaged"),
                    tr!(
                        "Le fichier de version de Forge est illisible. Faites une réinstallation propre.",
                        "The Forge version file can't be read. Do a clean reinstall."
                    ),
                ))?,
        ),
        None => None,
    };
    let instance = gp.instance(&server.id);
    // Dossier des natives propre à chaque compte : plusieurs parties peuvent tourner en même temps.
    let natives_dir = instance.join("natives").join(short_id(&account.uuid));
    mojang::extract_natives(&vanilla.natives, &natives_dir)?;

    let classpath = build_classpath(&gp, &server, &vanilla, &server_files, forge_json.is_some());
    let args = build_args(&ArgsCtx {
        vanilla: &vanilla.json,
        forge: forge_json.as_ref(),
        classpath: &classpath,
        natives_dir: &natives_dir,
        gp: &gp,
        instance: &instance,
        account: &account,
        settings: &settings,
        server: &server,
    });
    check(&cancel)?;
    start_game(&app, &java_path, &instance, args, &account).await?;
    {
        let mut cfg = state.config.lock();
        if !cfg.launched_once {
            cfg.launched_once = true;
            let _ = cfg.save();
        }
    }
    Ok(())
}

/// Crée un dossier, avec quelques essais : juste après une suppression, Windows peut
/// refuser l'accès un court instant.
async fn create_dir_retry(dir: &Path) -> AppResult<()> {
    let mut last = None;
    for i in 0..10u64 {
        match std::fs::create_dir_all(dir) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
        tokio::time::sleep(Duration::from_millis(200 * (i + 1))).await;
    }
    Err(AppError::io(tr!("Création du dossier du jeu", "Creating the game folder"), last.unwrap()))
}

/// Vérifie le compte sélectionné et renouvelle ses jetons si besoin.
pub async fn ensure_account(app: &AppHandle, state: &AppState) -> AppResult<Account> {
    let account = state
        .config
        .lock()
        .selected_account()
        .cloned()
        .ok_or_else(|| AppError::new("auth-none", tr!("Aucun compte", "No account"), tr!("Connectez-vous à votre compte Microsoft pour jouer.", "Sign in to your Microsoft account to play.")))?;
    let app2 = app.clone();
    let on_step = move |e: auth::StepEvent| {
        let _ = app2.emit("auth://step", e);
    };
    match auth::validate(&state.http, &account, &on_step).await {
        Ok(auth::Validation::Valid) => Ok(account),
        Ok(auth::Validation::Refreshed(acc)) => {
            let mut cfg = state.config.lock();
            cfg.upsert_account(acc.clone());
            let _ = cfg.save();
            Ok(acc)
        }
        Err(auth::AuthFailure::Network(e)) => Err(e),
        Err(auth::AuthFailure::Invalid(mut e)) => {
            if e.code == "auth-invalid" {
                e.code = "auth-expired".into();
            }
            Err(e)
        }
    }
}

fn build_classpath(
    gp: &GamePaths,
    server: &Server,
    vanilla: &mojang::Vanilla,
    files: &distro::ServerFiles,
    forge: bool,
) -> Vec<PathBuf> {
    // Bibliothèques Mojang puis du serveur ; même identifiant sans version : celle du serveur gagne.
    let mut order: Vec<String> = Vec::new();
    let mut map: HashMap<String, PathBuf> = HashMap::new();
    for (k, p) in vanilla.classpath_libs.iter().chain(files.classpath_libs.iter()) {
        if !map.contains_key(k) {
            order.push(k.clone());
        }
        map.insert(k.clone(), p.clone());
    }
    let mut cp = Vec::new();
    // Forge 1.17+ ne veut pas le jar du client dans le classpath.
    if !forge {
        let v = &server.minecraft_version;
        cp.push(gp.versions.join(v).join(format!("{v}.jar")));
    }
    cp.extend(order.into_iter().filter_map(|k| map.remove(&k)));
    cp
}

pub struct ArgsCtx<'a> {
    pub vanilla: &'a Value,
    pub forge: Option<&'a Value>,
    pub classpath: &'a [PathBuf],
    pub natives_dir: &'a Path,
    pub gp: &'a GamePaths,
    pub instance: &'a Path,
    pub account: &'a Account,
    pub settings: &'a Settings,
    pub server: &'a Server,
}

fn substitute(s: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find('}') {
            Some(end) => {
                let key = &after[..end];
                match vars.get(key) {
                    Some(v) => out.push_str(v),
                    None => {
                        out.push_str("${");
                        out.push_str(key);
                        out.push('}');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Arguments au format 1.13+ (chaînes ou objets { rules, value }).
fn process_args(list: Option<&Value>, features: &Features, vars: &HashMap<&str, String>) -> Vec<String> {
    let mut out = Vec::new();
    for arg in list.and_then(Value::as_array).into_iter().flatten() {
        match arg {
            Value::String(s) => out.push(substitute(s, vars)),
            Value::Object(o) => {
                if !mojang::rules_allow(o.get("rules"), features) {
                    continue;
                }
                match o.get("value") {
                    Some(Value::String(s)) => out.push(substitute(s, vars)),
                    Some(Value::Array(a)) => out.extend(a.iter().filter_map(Value::as_str).map(|s| substitute(s, vars))),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    out
}

pub fn build_args(ctx: &ArgsCtx) -> Vec<String> {
    let s = ctx.settings;
    let sep = system::classpath_separator();
    let (host, port) = ctx.server.host_port();
    let auto_connect = s.game.auto_connect && ctx.server.autoconnect;
    let features = Features { custom_resolution: !s.game.fullscreen, quick_play_multiplayer: auto_connect };
    let version_name = ctx
        .forge
        .and_then(|f| f.get("id").and_then(Value::as_str))
        .unwrap_or(&ctx.server.minecraft_version)
        .to_string();
    let p = |x: &Path| x.to_string_lossy().to_string();

    let mut vars: HashMap<&str, String> = HashMap::new();
    vars.insert("natives_directory", p(ctx.natives_dir));
    vars.insert("launcher_name", LAUNCHER_NAME.into());
    vars.insert("launcher_version", env!("CARGO_PKG_VERSION").into());
    vars.insert("classpath", ctx.classpath.iter().map(|c| p(c)).collect::<Vec<_>>().join(sep));
    vars.insert("classpath_separator", sep.into());
    vars.insert("library_directory", p(&ctx.gp.libraries));
    vars.insert("version_name", version_name.clone());
    vars.insert("auth_player_name", ctx.account.name.trim().to_string());
    vars.insert("game_directory", p(ctx.instance));
    vars.insert("assets_root", p(&ctx.gp.assets));
    vars.insert("game_assets", p(&ctx.gp.assets));
    vars.insert(
        "assets_index_name",
        ctx.vanilla.get("assets").and_then(Value::as_str).unwrap_or("").to_string(),
    );
    vars.insert("auth_uuid", ctx.account.uuid.trim().to_string());
    vars.insert("auth_access_token", ctx.account.mc_token.clone());
    vars.insert("auth_session", ctx.account.mc_token.clone());
    vars.insert("clientid", auth::AZURE_CLIENT_ID.into());
    vars.insert("auth_xuid", ctx.account.xuid.clone().unwrap_or_else(|| "0".into()));
    vars.insert("user_type", "msa".into());
    vars.insert("user_properties", "{}".into());
    vars.insert("version_type", ctx.vanilla.get("type").and_then(Value::as_str).unwrap_or("release").to_string());
    vars.insert("resolution_width", s.game.width.to_string());
    vars.insert("resolution_height", s.game.height.to_string());
    vars.insert("quickPlayMultiplayer", format!("{host}:{port}"));

    let mut args = Vec::new();
    // Arguments JVM : Minecraft puis Forge.
    args.extend(process_args(ctx.vanilla.pointer("/arguments/jvm"), &features, &vars));
    if let Some(f) = ctx.forge {
        args.extend(process_args(f.pointer("/arguments/jvm"), &features, &vars));
    }
    args.push(format!("-Xmx{}M", s.java.max_ram_mb));
    args.push(format!("-Xms{}M", s.java.min_ram_mb.min(s.java.max_ram_mb)));
    if s.java.jvm_args.is_empty() {
        args.extend(
            [
                "-XX:+UnlockExperimentalVMOptions",
                "-XX:+UseG1GC",
                "-XX:G1NewSizePercent=20",
                "-XX:G1ReservePercent=20",
                "-XX:MaxGCPauseMillis=50",
                "-XX:G1HeapRegionSize=32M",
            ]
            .map(String::from),
        );
    } else {
        args.extend(s.java.jvm_args.iter().cloned());
    }

    // Classe principale.
    let main_class = ctx
        .forge
        .and_then(|f| f.get("mainClass"))
        .or_else(|| ctx.vanilla.get("mainClass"))
        .and_then(Value::as_str)
        .unwrap_or("net.minecraft.client.main.Main");
    args.push(main_class.to_string());

    // Arguments du jeu : Minecraft puis Forge.
    args.extend(process_args(ctx.vanilla.pointer("/arguments/game"), &features, &vars));
    if s.game.fullscreen {
        args.push("--fullscreen".into());
    }
    if let Some(f) = ctx.forge {
        args.extend(process_args(f.pointer("/arguments/game"), &features, &vars));
    }
    args
}

// ---------------------------------------------------------------------------
// Partie en cours.

pub struct GameHandle {
    pub log: Arc<Mutex<VecDeque<String>>>,
    #[allow(dead_code)]
    pub name: String,
    #[allow(dead_code)]
    pub pid: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameExit {
    pub uuid: String,
    pub name: String,
    pub code: Option<i32>,
    pub crashed: bool,
    pub crash_report: Option<String>,
    pub log_tail: Vec<String>,
    pub duration_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameState {
    pub uuid: String,
    pub state: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameLog {
    pub uuid: String,
    pub lines: Vec<String>,
}

fn short_id(uuid: &str) -> String {
    uuid.chars().filter(|c| c.is_ascii_alphanumeric()).take(12).collect()
}

const LOG_KEEP: usize = 3000;

async fn start_game(app: &AppHandle, java: &Path, instance: &Path, args: Vec<String>, account: &Account) -> AppResult<()> {
    let state = app.state::<AppState>();
    {
        let shown: Vec<String> = args
            .iter()
            .map(|a| if a == &account.mc_token { "**********".to_string() } else { a.clone() })
            .collect();
        tracing::info!("Lancement : {} {}", java.display(), shown.join(" "));
    }
    let mut cmd = tokio::process::Command::new(java);
    cmd.args(&args)
        .current_dir(instance)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .env_remove("_JAVA_OPTIONS")
        .env_remove("JAVA_TOOL_OPTIONS")
        .kill_on_drop(false);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|e| {
        AppError::new(
            "java-start",
            tr!("Impossible de démarrer Minecraft", "Couldn't start Minecraft"),
            tr!(
                "Java n'a pas pu être lancé ({e}). Essayez une réinstallation propre depuis les réglages.",
                "Java couldn't be started ({e}). Try a clean reinstall from the settings."
            ),
        )
    })?;
    let started_at = SystemTime::now();
    let log: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::with_capacity(LOG_KEEP)));
    let uuid = account.uuid.clone();
    let name = account.name.clone();
    state.games.lock().insert(uuid.clone(), GameHandle { log: log.clone(), pid: child.id(), name: name.clone() });
    let _ = app.emit("game://state", GameState { uuid: uuid.clone(), state: "starting" });

    let pending: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let ready = CancellationToken::new();

    let reader = |stream: Box<dyn tokio::io::AsyncRead + Unpin + Send>| {
        let log = log.clone();
        let pending = pending.clone();
        let ready = ready.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stream).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if !ready.is_cancelled()
                    && (line.contains("Backend library: LWJGL") || line.contains("Created: ") || line.contains("Sound engine started"))
                {
                    ready.cancel();
                }
                {
                    let mut l = log.lock();
                    if l.len() >= LOG_KEEP {
                        l.pop_front();
                    }
                    l.push_back(line.clone());
                }
                pending.lock().push(line);
            }
        })
    };
    let out_task = reader(Box::new(child.stdout.take().unwrap()));
    let err_task = reader(Box::new(child.stderr.take().unwrap()));

    // Envoi groupé des lignes du journal à l'interface.
    let flusher = {
        let app = app.clone();
        let pending = pending.clone();
        let uuid = uuid.clone();
        let stop = CancellationToken::new();
        let stop2 = stop.clone();
        let handle = tokio::spawn(async move {
            loop {
                let batch: Vec<String> = std::mem::take(&mut *pending.lock());
                if !batch.is_empty() {
                    let _ = app.emit("game://log", GameLog { uuid: uuid.clone(), lines: batch });
                }
                tokio::select! {
                    _ = stop2.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_millis(300)) => {}
                }
            }
        });
        (stop, handle)
    };

    // Fenêtre du jeu ouverte : on range le launcher (selon le réglage).
    {
        let app = app.clone();
        let ready = ready.clone();
        let uuid = uuid.clone();
        tokio::spawn(async move {
            tokio::select! {
                _ = ready.cancelled() => {}
                _ = tokio::time::sleep(Duration::from_secs(120)) => {}
            }
            let st = app.state::<AppState>();
            if !st.games.lock().contains_key(&uuid) {
                return;
            }
            let _ = app.emit("game://state", GameState { uuid: uuid.clone(), state: "running" });
            let hide = st.config.lock().settings.launcher.hide_while_playing;
            if hide {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.minimize();
                }
            }
        });
    }

    // Fin de partie.
    {
        let app = app.clone();
        let instance = instance.to_path_buf();
        tokio::spawn(async move {
            let status = child.wait().await;
            let _ = out_task.await;
            let _ = err_task.await;
            flusher.0.cancel();
            let _ = flusher.1.await;
            ready.cancel();
            let code = status.ok().and_then(|s| s.code());
            let duration = started_at.elapsed().unwrap_or_default().as_secs();
            let crash_report = newest_crash_report(&instance, started_at);
            let crashed = code != Some(0) || crash_report.is_some();
            let tail: Vec<String> = {
                let l = log.lock();
                l.iter().skip(l.len().saturating_sub(80)).cloned().collect()
            };
            tracing::info!("Minecraft ({name}) s'est arrêté (code {code:?}, {duration} s)");
            let others = {
                let st = app.state::<AppState>();
                let mut games = st.games.lock();
                games.remove(&uuid);
                !games.is_empty()
            };
            // On revient au launcher quand plus aucune partie ne tourne, ou si celle-ci a planté.
            if crashed || !others {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.unminimize();
                    let _ = w.show();
                    if crashed {
                        let _ = w.set_focus();
                    }
                }
            }
            let _ = app.emit(
                "game://exit",
                GameExit {
                    uuid,
                    name,
                    code,
                    crashed,
                    crash_report: crash_report.map(|p| p.to_string_lossy().to_string()),
                    log_tail: tail,
                    duration_secs: duration,
                },
            );
        });
    }
    Ok(())
}

fn newest_crash_report(instance: &Path, since: SystemTime) -> Option<PathBuf> {
    std::fs::read_dir(instance.join("crash-reports"))
        .ok()?
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?.modified().ok()?;
            (m >= since).then_some((m, e.path()))
        })
        .max_by_key(|(m, _)| *m)
        .map(|(_, p)| p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn substitutes() {
        let mut v = HashMap::new();
        v.insert("a", "1".to_string());
        assert_eq!(substitute("x${a}y${b}z", &v), "x1y${b}z");
        assert_eq!(substitute("-Djava.library.path=${a}", &v), "-Djava.library.path=1");
        assert_eq!(substitute("${unclosed", &v), "${unclosed");
    }

    #[test]
    fn builds_forge_args() {
        let vanilla = json!({
            "assets": "5", "type": "release", "mainClass": "net.minecraft.client.main.Main",
            "arguments": {
                "jvm": [{"rules": [{"action": "allow", "os": {"name": "nope"}}], "value": ["-XstartOnFirstThread"]},
                        "-Djava.library.path=${natives_directory}", "-cp", "${classpath}"],
                "game": ["--username", "${auth_player_name}", "--accessToken", "${auth_access_token}",
                         {"rules": [{"action": "allow", "features": {"has_custom_resolution": true}}], "value": ["--width", "${resolution_width}", "--height", "${resolution_height}"]},
                         {"rules": [{"action": "allow", "features": {"is_quick_play_multiplayer": true}}], "value": ["--quickPlayMultiplayer", "${quickPlayMultiplayer}"]}]
            }
        });
        let forge = json!({
            "id": "1.20.1-forge-47.4.28", "mainClass": "cpw.mods.bootstraplauncher.BootstrapLauncher",
            "arguments": {"jvm": ["-p", "${library_directory}/a.jar${classpath_separator}${library_directory}/b.jar", "-DlibraryDirectory=${library_directory}"],
                          "game": ["--launchTarget", "forgeclient"]}
        });
        let gp = GamePaths::new(PathBuf::from("/d"));
        let acc = Account {
            uuid: "u".into(), name: "Steve".into(), mc_token: "tok".into(), mc_expires_at: 0,
            ms_access_token: String::new(), ms_refresh_token: String::new(), ms_expires_at: 0, xuid: None,
        };
        let mut settings = Settings::default();
        settings.java.max_ram_mb = 4096;
        settings.java.min_ram_mb = 1024;
        let raw = include_str!("../tests/distribution.json");
        let d: distro::Distribution = serde_json::from_str(raw).unwrap();
        let server = d.main_server().unwrap();
        let cp = vec![PathBuf::from("/d/x.jar"), PathBuf::from("/d/y.jar")];
        let args = build_args(&ArgsCtx {
            vanilla: &vanilla, forge: Some(&forge), classpath: &cp, natives_dir: Path::new("/n"), gp: &gp,
            instance: Path::new("/i"), account: &acc, settings: &settings, server,
        });
        let sep = system::classpath_separator();
        assert!(!args.contains(&"-XstartOnFirstThread".to_string()));
        assert!(args.contains(&"-Djava.library.path=/n".to_string()));
        assert!(args.contains(&format!("/d/x.jar{sep}/d/y.jar")));
        let lib = gp.libraries.to_string_lossy().to_string();
        assert!(args.contains(&format!("{lib}/a.jar{sep}{lib}/b.jar")));
        let main = args.iter().position(|a| a == "cpw.mods.bootstraplauncher.BootstrapLauncher").unwrap();
        let xmx = args.iter().position(|a| a == "-Xmx4096M").unwrap();
        assert!(xmx < main);
        assert_eq!(args[main + 1..main + 5], ["--username", "Steve", "--accessToken", "tok"]);
        assert!(args.contains(&"--width".to_string()));
        // autoconnect désactivé dans la distribution : pas de connexion directe.
        assert!(!args.contains(&"--quickPlayMultiplayer".to_string()));
        assert_eq!(args.last().unwrap(), "forgeclient");
    }
}
