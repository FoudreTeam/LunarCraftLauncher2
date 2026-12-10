//! Identifiants Maven (groupe:artefact:version:classifieur@extension), comme Helios.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MavenId {
    pub group: String,
    pub artifact: String,
    pub version: String,
    pub classifier: Option<String>,
    pub extension: String,
}

impl MavenId {
    pub fn parse(id: &str) -> Option<Self> {
        let (main, ext) = match id.split_once('@') {
            Some((m, e)) if !e.is_empty() && !e.contains(':') => (m, e.to_string()),
            Some(_) => return None,
            None => (id, "jar".to_string()),
        };
        let parts: Vec<&str> = main.split(':').collect();
        if parts.len() < 2 || parts.len() > 4 || parts.iter().any(|p| p.is_empty()) {
            return None;
        }
        Some(Self {
            group: parts[0].to_string(),
            artifact: parts[1].to_string(),
            version: parts.get(2).map(|s| s.to_string()).unwrap_or_default(),
            classifier: parts.get(3).map(|s| s.to_string()),
            extension: ext,
        })
    }

    /// Chemin relatif au dépôt Maven (avec des « / »).
    pub fn path(&self) -> String {
        let classifier = self.classifier.as_ref().map(|c| format!("-{c}")).unwrap_or_default();
        format!(
            "{}/{}/{}/{}-{}{}.{}",
            self.group.replace('.', "/"),
            self.artifact,
            self.version,
            self.artifact,
            self.version,
            classifier,
            self.extension
        )
    }

    /// Identifiant sans version : sert à faire primer une bibliothèque du serveur
    /// sur celle de Mojang (même groupe, artefact et classifieur).
    pub fn versionless(&self) -> String {
        match &self.classifier {
            Some(c) => format!("{}:{}:{}", self.group, self.artifact, c),
            None => format!("{}:{}", self.group, self.artifact),
        }
    }
}

/// Clé sans version d'un nom de bibliothèque Mojang (« groupe:artefact:version[:classifieur] »).
pub fn mojang_versionless(name: &str) -> String {
    let parts: Vec<&str> = name.split(':').collect();
    match parts.len() {
        0 | 1 => name.to_string(),
        2 | 3 => format!("{}:{}", parts[0], parts[1]),
        _ => format!("{}:{}:{}", parts[0], parts[1], parts[3]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_builds_paths() {
        let m = MavenId::parse("net.minecraftforge:forge:1.20.1-47.4.28:universal").unwrap();
        assert_eq!(m.path(), "net/minecraftforge/forge/1.20.1-47.4.28/forge-1.20.1-47.4.28-universal.jar");
        assert_eq!(m.versionless(), "net.minecraftforge:forge:universal");
        let m = MavenId::parse("squeek.appleskin:appleskin:2.5.1+mc1.20.1@jar").unwrap();
        assert_eq!(m.extension, "jar");
        assert_eq!(m.version, "2.5.1+mc1.20.1");
        assert!(MavenId::parse("servers.dat1.20").is_none());
        assert_eq!(mojang_versionless("org.lwjgl:lwjgl:3.3.1:natives-windows"), "org.lwjgl:lwjgl:natives-windows");
    }
}
