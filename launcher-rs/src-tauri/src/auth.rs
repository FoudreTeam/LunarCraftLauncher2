//! Comptes Microsoft : connexion, renouvellement des jetons, profil Minecraft.
//!
//! Même application Azure que l'ancien launcher : les comptes importés restent valides.

use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};

use crate::config::Account;
use crate::error::AppError;

pub const AZURE_CLIENT_ID: &str = "1ce6e35a-126f-48fd-97fb-54d143ac6d45";
pub const REDIRECT_URI: &str = "https://login.microsoftonline.com/common/oauth2/nativeclient";
const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const XBL_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_LOGIN_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
const SCOPE: &str = "XboxLive.signin offline_access";

/// Marge avant expiration en dessous de laquelle on renouvelle le jeton.
const REFRESH_MARGIN_MS: i64 = 5 * 60 * 1000;

pub fn login_url() -> String {
    format!(
        "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize?prompt=select_account&client_id={AZURE_CLIENT_ID}&response_type=code&scope={}&redirect_uri={}",
        urlencoding::encode(SCOPE),
        urlencoding::encode(REDIRECT_URI)
    )
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    MsToken,
    Xbl,
    Xsts,
    McToken,
    McProfile,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepEvent {
    pub step: Step,
    /// « active », « done », « retry » ou « error ».
    pub state: &'static str,
    pub attempt: u32,
}

pub type StepFn<'a> = &'a (dyn Fn(StepEvent) + Send + Sync);

/// Échec d'une étape : réseau (on garde le compte) ou refus (il faut se reconnecter).
#[derive(Debug)]
pub enum AuthFailure {
    Network(AppError),
    Invalid(AppError),
}

impl AuthFailure {
    pub fn into_error(self) -> AppError {
        match self {
            AuthFailure::Network(e) | AuthFailure::Invalid(e) => e,
        }
    }
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn step_title(step: Step) -> &'static str {
    match step {
        Step::MsToken => "Connexion à Microsoft",
        Step::Xbl => "Connexion à Xbox Live",
        Step::Xsts => "Autorisation Xbox",
        Step::McToken => "Connexion à Minecraft",
        Step::McProfile => "Récupération du profil Minecraft",
    }
}

enum Body {
    Form(Vec<(&'static str, String)>),
    Json(Value),
    None,
}

/// Une requête d'une étape, avec 3 essais en cas de souci réseau ou de serveur indisponible.
async fn call(
    client: &reqwest::Client,
    step: Step,
    url: &str,
    body: Body,
    bearer: Option<&str>,
    on_step: StepFn<'_>,
) -> Result<Value, AuthFailure> {
    const ATTEMPTS: u32 = 3;
    let mut last = String::new();
    for attempt in 1..=ATTEMPTS {
        on_step(StepEvent { step, state: if attempt == 1 { "active" } else { "retry" }, attempt });
        let mut req = match &body {
            Body::None => client.get(url),
            _ => client.post(url),
        }
        .timeout(Duration::from_secs(20))
        .header("Accept", "application/json");
        if let Some(b) = bearer {
            req = req.bearer_auth(b);
        }
        req = match &body {
            Body::Form(f) => req.form(f),
            Body::Json(j) => req.json(j),
            Body::None => req,
        };
        match req.send().await {
            Err(e) => last = e.to_string(),
            Ok(res) => {
                let status = res.status();
                let text = res.text().await.unwrap_or_default();
                let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
                if status.is_success() {
                    on_step(StepEvent { step, state: "done", attempt });
                    return Ok(value);
                }
                if status.is_server_error() || status.as_u16() == 429 {
                    last = format!("HTTP {status}");
                } else {
                    on_step(StepEvent { step, state: "error", attempt });
                    return Err(AuthFailure::Invalid(explain(step, status.as_u16(), &value)));
                }
            }
        }
        if attempt < ATTEMPTS {
            tokio::time::sleep(Duration::from_millis(if attempt == 1 { 1500 } else { 4000 })).await;
        }
    }
    on_step(StepEvent { step, state: "error", attempt: ATTEMPTS });
    Err(AuthFailure::Network(AppError::new(
        "network",
        format!("{} impossible", step_title(step)),
        format!(
            "Les serveurs ne répondent pas pour le moment. Vérifiez votre connexion internet ou réessayez dans quelques minutes.\n({last})"
        ),
    )))
}

fn explain(step: Step, status: u16, body: &Value) -> AppError {
    if step == Step::Xsts {
        let code = body.get("XErr").and_then(Value::as_u64).unwrap_or(0);
        let msg = match code {
            2148916233 => Some("Ce compte Microsoft n'a pas de profil Xbox. Connectez-vous une fois sur minecraft.net pour en créer un, puis réessayez."),
            2148916235 => Some("Xbox Live n'est pas disponible dans votre pays."),
            2148916236 | 2148916237 => Some("Ce compte doit être vérifié comme adulte sur la page Xbox (Corée du Sud)."),
            2148916238 => Some("Ce compte appartient à un mineur : un adulte doit l'ajouter à une famille Microsoft pour qu'il puisse jouer."),
            _ => None,
        };
        if let Some(m) = msg {
            return AppError::new("auth-invalid", "Compte Xbox non autorisé", m);
        }
    }
    if step == Step::McProfile && status == 404 {
        return AppError::new(
            "auth-no-game",
            "Minecraft non acheté",
            "Ce compte Microsoft ne possède pas Minecraft Java Edition.",
        );
    }
    if step == Step::McToken && status == 403 {
        return AppError::new(
            "auth-invalid",
            "Connexion à Minecraft refusée",
            "Minecraft refuse ce compte pour le moment. Si vous venez d'acheter le jeu, réessayez dans quelques minutes.",
        );
    }
    let detail = body
        .get("error_description")
        .or_else(|| body.get("errorMessage"))
        .and_then(Value::as_str)
        .unwrap_or("");
    AppError::new(
        "auth-invalid",
        format!("{} refusée", step_title(step)),
        format!("Votre session a expiré ou a été révoquée. Reconnectez-vous à votre compte. (HTTP {status}) {detail}"),
    )
}

struct MsTokens {
    access: String,
    refresh: String,
    expires_at: i64,
}

async fn ms_token(client: &reqwest::Client, grant: (&'static str, String), on_step: StepFn<'_>) -> Result<MsTokens, AuthFailure> {
    let (kind, value) = grant;
    let mut form = vec![
        ("client_id", AZURE_CLIENT_ID.to_string()),
        ("scope", SCOPE.to_string()),
        ("redirect_uri", REDIRECT_URI.to_string()),
    ];
    if kind == "code" {
        form.push(("code", value));
        form.push(("grant_type", "authorization_code".into()));
    } else {
        form.push(("refresh_token", value));
        form.push(("grant_type", "refresh_token".into()));
    }
    let v = call(client, Step::MsToken, TOKEN_URL, Body::Form(form), None, on_step).await?;
    Ok(MsTokens {
        access: v.get("access_token").and_then(Value::as_str).unwrap_or_default().to_string(),
        refresh: v.get("refresh_token").and_then(Value::as_str).unwrap_or_default().to_string(),
        expires_at: now_ms() + v.get("expires_in").and_then(Value::as_i64).unwrap_or(3600) * 1000,
    })
}

struct McSession {
    token: String,
    expires_at: i64,
    xuid: Option<String>,
}

/// Xbox Live → XSTS → jeton Minecraft.
async fn minecraft_session(client: &reqwest::Client, ms_access: &str, on_step: StepFn<'_>) -> Result<McSession, AuthFailure> {
    let xbl = call(
        client,
        Step::Xbl,
        XBL_URL,
        Body::Json(json!({
            "Properties": {"AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={ms_access}")},
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        })),
        None,
        on_step,
    )
    .await?;
    let xbl_token = xbl.get("Token").and_then(Value::as_str).unwrap_or_default();
    let xsts = call(
        client,
        Step::Xsts,
        XSTS_URL,
        Body::Json(json!({
            "Properties": {"SandboxId": "RETAIL", "UserTokens": [xbl_token]},
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        })),
        None,
        on_step,
    )
    .await?;
    let xsts_token = xsts.get("Token").and_then(Value::as_str).unwrap_or_default();
    let uhs = xsts.pointer("/DisplayClaims/xui/0/uhs").and_then(Value::as_str).unwrap_or_default();
    let xuid = xsts.pointer("/DisplayClaims/xui/0/xid").and_then(Value::as_str).map(String::from);
    let mc = call(
        client,
        Step::McToken,
        MC_LOGIN_URL,
        Body::Json(json!({ "identityToken": format!("XBL3.0 x={uhs};{xsts_token}") })),
        None,
        on_step,
    )
    .await?;
    Ok(McSession {
        token: mc.get("access_token").and_then(Value::as_str).unwrap_or_default().to_string(),
        expires_at: now_ms() + mc.get("expires_in").and_then(Value::as_i64).unwrap_or(86400) * 1000,
        xuid,
    })
}

async fn profile(client: &reqwest::Client, mc_token: &str, on_step: StepFn<'_>) -> Result<(String, String), AuthFailure> {
    let p = call(client, Step::McProfile, MC_PROFILE_URL, Body::None, Some(mc_token), on_step).await?;
    let id = p.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
    let name = p.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
    if id.is_empty() || name.is_empty() {
        return Err(AuthFailure::Invalid(AppError::new(
            "auth-no-game",
            "Profil Minecraft introuvable",
            "Ce compte n'a pas encore de profil Minecraft Java. Créez-le sur minecraft.net puis réessayez.",
        )));
    }
    Ok((id, name))
}

/// Connexion complète après la fenêtre Microsoft.
pub async fn login_with_code(client: &reqwest::Client, code: String, on_step: StepFn<'_>) -> Result<Account, AuthFailure> {
    let ms = ms_token(client, ("code", code), on_step).await?;
    let mc = minecraft_session(client, &ms.access, on_step).await?;
    let (uuid, name) = profile(client, &mc.token, on_step).await?;
    Ok(Account {
        uuid,
        name,
        mc_token: mc.token,
        mc_expires_at: mc.expires_at,
        ms_access_token: ms.access,
        ms_refresh_token: ms.refresh,
        ms_expires_at: ms.expires_at,
        xuid: mc.xuid,
    })
}

pub enum Validation {
    /// Le jeton est encore valide.
    Valid,
    /// Les jetons ont été renouvelés.
    Refreshed(Account),
}

/// Vérifie le compte avant le lancement, et renouvelle les jetons si besoin.
pub async fn validate(client: &reqwest::Client, account: &Account, on_step: StepFn<'_>) -> Result<Validation, AuthFailure> {
    let now = now_ms();
    if account.mc_expires_at - REFRESH_MARGIN_MS > now && !account.mc_token.is_empty() {
        return Ok(Validation::Valid);
    }
    let mut acc = account.clone();

    // Jeton Microsoft encore valide : on le réutilise, sinon on le renouvelle.
    let mut session = None;
    if acc.ms_expires_at - REFRESH_MARGIN_MS > now && !acc.ms_access_token.is_empty() {
        match minecraft_session(client, &acc.ms_access_token, on_step).await {
            Ok(s) => session = Some(s),
            Err(AuthFailure::Network(e)) => return Err(AuthFailure::Network(e)),
            Err(AuthFailure::Invalid(_)) => {} // Jeton refusé par Xbox : renouvellement complet.
        }
    }
    let session = match session {
        Some(s) => s,
        None => {
            let ms = ms_token(client, ("refresh", acc.ms_refresh_token.clone()), on_step).await?;
            acc.ms_access_token = ms.access;
            if !ms.refresh.is_empty() {
                acc.ms_refresh_token = ms.refresh;
            }
            acc.ms_expires_at = ms.expires_at;
            minecraft_session(client, &acc.ms_access_token, on_step).await?
        }
    };
    let (uuid, name) = profile(client, &session.token, on_step).await?;
    if uuid != acc.uuid {
        return Err(AuthFailure::Invalid(AppError::new(
            "auth-invalid",
            "Compte différent",
            "La session Microsoft ne correspond plus à ce compte. Reconnectez-vous.",
        )));
    }
    acc.name = name;
    acc.mc_token = session.token;
    acc.mc_expires_at = session.expires_at;
    if session.xuid.is_some() {
        acc.xuid = session.xuid;
    }
    Ok(Validation::Refreshed(acc))
}
