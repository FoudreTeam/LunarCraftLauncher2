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
        Self::new("cancelled", "Lancement annulé", "Le lancement a été annulé.")
    }

    pub fn io(context: &str, err: std::io::Error) -> Self {
        let message = match err.kind() {
            std::io::ErrorKind::PermissionDenied => format!(
                "{context} : accès refusé. Un fichier est peut-être utilisé par un autre programme (Minecraft, antivirus…)."
            ),
            std::io::ErrorKind::StorageFull => format!("{context} : le disque est plein."),
            _ => format!("{context} : {err}"),
        };
        Self::new("io", "Erreur de fichier", message)
    }

    pub fn network(context: &str, err: impl std::fmt::Display) -> Self {
        Self::new(
            "network",
            "Problème de connexion",
            format!("{context}. Vérifiez votre connexion internet puis réessayez.\n({err})"),
        )
    }

    pub fn other(title: &str, message: impl Into<String>) -> Self {
        Self::new("other", title, message)
    }

    pub fn is_cancelled(&self) -> bool {
        self.code == "cancelled"
    }
}

pub type AppResult<T> = Result<T, AppError>;
