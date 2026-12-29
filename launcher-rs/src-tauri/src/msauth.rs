//! Fenêtre de connexion Microsoft.
//!
//! La page de Microsoft est dessinée par des scripts chargés depuis plusieurs de ses serveurs : si
//! l'un d'eux est bloqué, ou si le moteur web (WebView2) a un souci, elle reste blanche sans aucun
//! message. On surveille donc ce qui s'affiche vraiment. Page restée blanche : on recommence avec
//! un moteur web tout neuf (dossier vide, sans carte graphique), puis on explique quoi faire.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Deserialize;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::auth;
use crate::error::{AppError, AppResult};
use crate::paths;

const LABEL_PREFIX: &str = "msauth-";

/// Page entièrement chargée mais vide depuis ce temps : elle est restée blanche.
const BLANK_LOADED: Duration = Duration::from_secs(10);
/// Rien d'affiché du tout depuis ce temps, même si la page n'a pas fini de charger.
const BLANK_ANY: Duration = Duration::from_secs(30);
/// Fermée par le joueur après ce temps sans rien avoir affiché : elle était blanche.
const CLOSED_BLANK: Duration = Duration::from_secs(5);

/// Une page est déjà restée blanche : on commence directement avec le moteur web tout neuf.
static PREFER_CLEAN: AtomicBool = AtomicBool::new(false);
/// Chaque fenêtre a son propre nom (la précédente peut mettre un instant à disparaître).
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Retient les fichiers que la page n'a pas pu charger (nom du serveur seulement).
const WATCH_JS: &str = r#"(() => {
    const bad = [];
    try { Object.defineProperty(window, '__launcherBad', { value: bad }); } catch { return; }
    window.addEventListener('error', e => {
        try {
            const t = e.target;
            const u = t && t !== window && (t.src || t.href);
            const m = u ? new URL(u, location.href).host : 'script: ' + String(e.message || '').slice(0, 140);
            if (bad.length < 12 && !bad.includes(m)) bad.push(m);
        } catch {}
    }, true);
})();"#;

/// Que voit le joueur ? Du texte, un champ ou un bouton : la page est affichée.
const PROBE_JS: &str = r#"(() => {
    try {
        const vis = e => { const r = e.getBoundingClientRect(); return r.width > 4 && r.height > 4; };
        const b = document.body;
        const shown = !!b && ((b.innerText || '').trim().length > 0
            || [...document.querySelectorAll('input:not([type=hidden]),button')].some(vis));
        return JSON.stringify({ shown, loaded: document.readyState === 'complete', page: location.host + location.pathname, bad: window.__launcherBad || [] });
    } catch (e) { return JSON.stringify({ shown: false, loaded: false, page: '', bad: ['script: ' + e] }); }
})()"#;

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
struct Probe {
    shown: bool,
    loaded: bool,
    page: String,
    bad: Vec<String>,
}

/// Réponse de la page. Selon le système, le texte arrive une ou deux fois encodé en JSON.
fn parse_probe(raw: &str) -> Option<Probe> {
    serde_json::from_str::<Probe>(raw)
        .ok()
        .or_else(|| serde_json::from_str::<String>(raw).ok().and_then(|s| serde_json::from_str(&s).ok()))
}

/// Adresse sans ses paramètres : ils contiennent le code de connexion, à ne jamais écrire dans les journaux.
fn place(u: &url::Url) -> String {
    format!("{}{}", u.host_str().unwrap_or(u.scheme()), u.path())
}

enum Outcome {
    /// Code de connexion, refus, ou fenêtre fermée par le joueur.
    Done(AppResult<String>),
    /// La page n'a jamais rien affiché.
    Blank(Probe),
}

fn cancelled(message: String) -> AppError {
    AppError::new("login-cancelled", tr!("Connexion annulée", "Sign-in cancelled"), message)
}

/// Dossier des moteurs web temporaires, vidé à chaque connexion.
fn clean_root() -> PathBuf {
    paths::launcher_dir().join("connexion-webview")
}

/// Version de WebView2 (Windows) ou du moteur web du système.
pub fn engine_version() -> String {
    tauri::webview_version().unwrap_or_else(|e| format!("introuvable ({e})"))
}

/// La fenêtre de connexion ouverte, s'il y en a une.
pub fn focus(app: &AppHandle) {
    if let Some((_, w)) = app.webview_windows().into_iter().find(|(l, _)| l.starts_with(LABEL_PREFIX)) {
        let _ = w.set_focus();
    }
}

/// Ouvre la fenêtre de connexion et renvoie le code donné par Microsoft.
pub async fn ask_code(app: &AppHandle) -> AppResult<String> {
    let mut clean = PREFER_CLEAN.load(Ordering::SeqCst);
    loop {
        match open_once(app, clean).await? {
            Outcome::Done(r) => {
                match &r {
                    Ok(_) => tracing::info!("Connexion Microsoft : code reçu"),
                    Err(e) => tracing::info!("Connexion Microsoft : {} ({})", e.title, e.code),
                }
                return r;
            }
            Outcome::Blank(p) => {
                tracing::warn!(
                    "Connexion Microsoft : page restée blanche (page « {} », chargée : {}, moteur neuf : {clean}, en échec : {:?})",
                    p.page, p.loaded, p.bad
                );
                PREFER_CLEAN.store(true, Ordering::SeqCst);
                if clean {
                    return Err(blank_error(&p));
                }
                clean = true;
                let _ = app.emit("auth://blank-retry", ());
            }
        }
    }
}

async fn open_once(app: &AppHandle, clean: bool) -> AppResult<Outcome> {
    let title = || tr!("Connexion", "Sign-in");
    let (tx, mut rx) = tokio::sync::oneshot::channel::<AppResult<String>>();
    let tx = Arc::new(Mutex::new(Some(tx)));
    let send = move |r: AppResult<String>| {
        if let Some(t) = tx.lock().take() {
            let _ = t.send(r);
        }
    };

    let url: url::Url = auth::login_url().parse().map_err(|_| AppError::other(title(), tr!("Adresse invalide", "Invalid address")))?;
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    tracing::info!("Connexion Microsoft : ouverture de la fenêtre (moteur neuf : {clean})");

    let send_nav = send.clone();
    let mut builder = WebviewWindowBuilder::new(app, format!("{LABEL_PREFIX}{n}"), WebviewUrl::External(url))
        .title(tr!("Connexion à votre compte Microsoft", "Sign in to your Microsoft account"))
        .inner_size(520.0, 680.0)
        .resizable(false)
        .center()
        .initialization_script(WATCH_JS)
        .on_page_load(|_, p| {
            let step = if matches!(p.event(), PageLoadEvent::Started) { "début" } else { "fin" };
            tracing::debug!("Connexion Microsoft : {step} {}", place(p.url()));
        })
        .on_navigation(move |u| {
            if !u.as_str().starts_with(auth::REDIRECT_URI) {
                return true;
            }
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
                    Err(cancelled(tr!("La connexion a été annulée.", "The sign-in was cancelled.")))
                }
                (None, e) => Err(AppError::new("auth-invalid", tr!("Connexion refusée", "Sign-in refused"), e.unwrap_or_default())),
            });
            false
        });
    if clean {
        let root = clean_root();
        // Un ancien dossier encore utilisé par Windows reste là : il sera effacé la fois suivante.
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join(format!("{}-{n}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        builder = builder
            .data_directory(dir)
            // Les premières options sont celles de Tauri : en ajouter remplace ses valeurs.
            .additional_browser_args("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-gpu");
    }
    if let Some(p) = app.get_webview_window("main") {
        builder = builder.parent(&p).map_err(|e| AppError::other(title(), e.to_string()))?;
    }
    let win = builder.build().map_err(|e| {
        tracing::error!("Connexion Microsoft : fenêtre impossible : {e}");
        AppError::other(title(), tr!("Fenêtre de connexion impossible : {e}", "Couldn't open the sign-in window: {e}"))
    })?;
    {
        let send = send.clone();
        win.on_window_event(move |e| {
            if matches!(e, tauri::WindowEvent::Destroyed) {
                send(Err(cancelled(tr!("La fenêtre de connexion a été fermée.", "The sign-in window was closed."))));
            }
        });
    }

    let last = Arc::new(Mutex::new(Probe::default()));
    let opened = Instant::now();
    let outcome = tokio::select! {
        r = &mut rx => {
            let r = r.unwrap_or_else(|_| Err(cancelled(tr!("La fenêtre de connexion a été fermée.", "The sign-in window was closed."))));
            let p = last.lock().clone();
            // Fermée par le joueur alors que rien ne s'était affiché : on l'aide au lieu de ne rien dire
            // (sans rouvrir la fenêtre d'office). Le prochain essai se fera avec un moteur neuf.
            match r {
                Err(e) if e.code == "login-cancelled" && !p.shown && opened.elapsed() > CLOSED_BLANK => {
                    tracing::warn!("Connexion Microsoft : fenêtre fermée alors qu'elle était encore blanche (en échec : {:?})", p.bad);
                    PREFER_CLEAN.store(true, Ordering::SeqCst);
                    Outcome::Done(Err(blank_error(&p)))
                }
                r => Outcome::Done(r),
            }
        }
        p = wait_blank(&win, last.clone()) => Outcome::Blank(p),
    };
    let _ = win.destroy();
    Ok(outcome)
}

/// Se termine seulement si la page reste blanche. Dès qu'elle a affiché quelque chose, on ne
/// touche plus à la fenêtre : le joueur est peut-être en train de taper son mot de passe.
async fn wait_blank(win: &WebviewWindow, last: Arc<Mutex<Probe>>) -> Probe {
    let start = Instant::now();
    let mut loaded_since: Option<Instant> = None;
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let slot = last.clone();
        let _ = win.eval_with_callback(PROBE_JS, move |raw| {
            if let Some(p) = parse_probe(&raw) {
                let mut l = slot.lock();
                let shown = l.shown || p.shown;
                *l = p;
                l.shown = shown;
            }
        });
        let p = last.lock().clone();
        if p.shown {
            tracing::info!("Connexion Microsoft : page affichée en {:.0} s ({})", start.elapsed().as_secs_f32(), p.page);
            return std::future::pending().await;
        }
        loaded_since = if p.loaded { loaded_since.or(Some(Instant::now())) } else { None };
        if loaded_since.is_some_and(|t| t.elapsed() >= BLANK_LOADED) || start.elapsed() >= BLANK_ANY {
            return p;
        }
    }
}

fn blank_error(p: &Probe) -> AppError {
    let hosts: Vec<&str> = p.bad.iter().filter(|b| !b.starts_with("script:")).map(String::as_str).collect();
    let version = engine_version();
    let why = if hosts.is_empty() {
        tr!(
            "La page de connexion reste blanche. Un antivirus, un VPN ou un moteur web abîmé peut en être la cause.",
            "The sign-in page stays blank. An antivirus, a VPN or a damaged web engine can cause this."
        )
    } else {
        let list = hosts.join(", ");
        tr!(
            "La page de connexion reste blanche car des serveurs de Microsoft sont bloqués sur ce PC : {list}. Un antivirus, un bloqueur de publicités, un VPN ou un DNS filtrant peut en être la cause.",
            "The sign-in page stays blank because some Microsoft servers are blocked on this PC: {list}. An antivirus, an ad blocker, a VPN or a filtering DNS can cause this."
        )
    };
    let what = tr!(
        "Mettez-les en pause le temps de vous connecter, ou essayez une autre connexion internet (partage du téléphone), puis réessayez. Vous pouvez aussi réinstaller WebView2, le composant de Microsoft qui affiche cette page.",
        "Pause them while you sign in, or try another internet connection (phone hotspot), then try again. You can also reinstall WebView2, the Microsoft component that displays this page."
    );
    AppError::new(
        "login-blank",
        tr!("La page de Microsoft ne s'affiche pas", "The Microsoft page doesn't show up"),
        format!("{why}\n\n{what}\n\n(WebView2 {version})"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_probe_encoded_once_or_twice() {
        let once = r#"{"shown":false,"loaded":true,"page":"login.live.com/x","bad":["logincdn.msauth.net"]}"#;
        let twice = serde_json::to_string(once).unwrap();
        let p = parse_probe(once).unwrap();
        assert!(p.loaded && !p.shown);
        assert_eq!(parse_probe(&twice), Some(p));
        assert_eq!(parse_probe("null"), None);
    }

    #[test]
    fn never_logs_the_code() {
        let u: url::Url = "https://login.live.com/oauth20_authorize.srf?code=SECRET#x".parse().unwrap();
        assert_eq!(place(&u), "login.live.com/oauth20_authorize.srf");
    }

    #[test]
    fn blank_error_names_blocked_servers() {
        let e = blank_error(&Probe { bad: vec!["logincdn.msauth.net".into(), "script: x".into()], ..Default::default() });
        assert_eq!(e.code, "login-blank");
        assert!(e.message.contains("logincdn.msauth.net") && !e.message.contains("script:"));
    }
}
