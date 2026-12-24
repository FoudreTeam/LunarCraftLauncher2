//! Langue des messages envoyés à l'interface (erreurs, étapes du lancement).
//!
//! Réglage « language » : « system » (par défaut), « fr » ou « en ». En mode système, une
//! langue francophone (fr, fr-FR, fr-CA, fr-BE, fr-CH…) donne le français, toute autre langue
//! donne l'anglais.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Langue du système d'exploitation (ex. « fr-FR », « en-US »).
pub fn system_locale() -> String {
    sys_locale::get_locale().unwrap_or_default()
}

/// Une locale est-elle francophone ?
pub fn is_french(locale: &str) -> bool {
    let l = locale.trim().to_ascii_lowercase();
    l == "fr" || l.starts_with("fr-") || l.starts_with("fr_")
}

/// Langue effective (« fr » ou « en ») pour un réglage donné.
pub fn resolve(setting: &str) -> &'static str {
    match setting {
        "fr" => "fr",
        "en" => "en",
        _ => {
            if is_french(&system_locale()) {
                "fr"
            } else {
                "en"
            }
        }
    }
}

/// Applique le réglage de langue (au démarrage et à chaque enregistrement des réglages).
pub fn apply(setting: &str) {
    ENGLISH.store(resolve(setting) == "en", Ordering::Relaxed);
}

pub fn en() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// Texte traduit : `tr!("Bonjour {nom}", "Hello {nom}")`, avec arguments éventuels comme `format!`.
macro_rules! tr {
    ($fr:literal, $en:literal $(,)?) => {
        if $crate::i18n::en() { format!($en) } else { format!($fr) }
    };
    ($fr:literal, $en:literal, $($arg:expr),+ $(,)?) => {
        if $crate::i18n::en() { format!($en, $($arg),+) } else { format!($fr, $($arg),+) }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn francophone_locales() {
        for l in ["fr", "fr-FR", "fr-CA", "fr_BE", "FR-ch"] {
            assert!(is_french(l), "{l}");
        }
        for l in ["en-US", "de-DE", "", "frr", "es"] {
            assert!(!is_french(l), "{l}");
        }
        assert_eq!(resolve("fr"), "fr");
        assert_eq!(resolve("en"), "en");
    }

    #[test]
    fn macro_switches() {
        let n = 3;
        ENGLISH.store(true, Ordering::Relaxed);
        assert_eq!(tr!("{n} fichiers", "{n} files"), "3 files");
        assert_eq!(tr!("{} fichiers", "{} files", n), "3 files");
        ENGLISH.store(false, Ordering::Relaxed);
        assert_eq!(tr!("{n} fichiers", "{n} files"), "3 fichiers");
    }
}
