use serde::Serialize;

/// Erreur renvoyée à l'interface : un titre court et un message lisible par un joueur.
#[derive(Debug, Clone, Serialize, thiserror::Error)]
#[error("{title}: {message}")]
pub struct AppError {
    pub title: String,
    pub message: String,
    /// Code machine (ex. "cancelled", "network", "auth-invalid") pour que l'interface réagisse.
    pub code: String,
}

impl AppError {
    pub fn new(code: &str, title: impl Into<String>, message: impl Into<String>) -> Self {
        Self { title: title.into(), message: message.into(), code: code.to_string() }
    }

    pub fn cancelled() -> Self {
        Self::new("cancelled", tr!("Lancement annulé", "Launch cancelled"), tr!("Le lancement a été annulé.", "The launch was cancelled."))
    }

    pub fn io(context: impl AsRef<str>, err: std::io::Error) -> Self {
        let context = context.as_ref();
        let message = match err.kind() {
            std::io::ErrorKind::PermissionDenied => tr!(
                "{context} : accès refusé. Un fichier est peut-être utilisé par un autre programme (Minecraft, antivirus…).",
                "{context}: access denied. A file may be in use by another program (Minecraft, antivirus…)."
            ),
            std::io::ErrorKind::StorageFull => tr!("{context} : le disque est plein.", "{context}: the disk is full."),
            _ => tr!("{context} : {err}", "{context}: {err}"),
        };
        Self::new("io", tr!("Erreur de fichier", "File error"), message)
    }

    pub fn network(context: impl AsRef<str>, err: impl std::fmt::Display) -> Self {
        let context = context.as_ref();
        Self::new(
            "network",
            tr!("Problème de connexion", "Connection problem"),
            tr!(
                "{context}. Vérifiez votre connexion internet puis réessayez.\n({err})",
                "{context}. Check your internet connection and try again.\n({err})"
            ),
        )
    }

    pub fn other(title: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new("other", title, message)
    }

    pub fn is_cancelled(&self) -> bool {
        self.code == "cancelled"
    }
}

pub type AppResult<T> = Result<T, AppError>;
