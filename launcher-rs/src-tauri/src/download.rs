//! Vérification et téléchargement des fichiers du jeu.
//!
//! - Un fichier déjà présent et identique n'est jamais retéléchargé.
//! - Les empreintes déjà calculées sont mémorisées (taille + date de modification),
//!   pour ne pas relire des centaines de Mo à chaque lancement.
//! - Chaque téléchargement va d'abord dans un fichier temporaire, vérifié (taille et
//!   empreinte) avant de remplacer le vrai fichier : un fichier abîmé ne reste jamais.
//! - Nouvelles tentatives automatiques, téléchargements en parallèle, annulation.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use futures_util::{stream, StreamExt};
use md5::Digest as _;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

use crate::error::{AppError, AppResult};
use crate::paths;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hash {
    Md5(String),
    Sha1(String),
    Sha256(String),
}

impl Hash {
    fn algo(&self) -> &'static str {
        match self {
            Hash::Md5(_) => "md5",
            Hash::Sha1(_) => "sha1",
            Hash::Sha256(_) => "sha256",
        }
    }
    fn value(&self) -> &str {
        match self {
            Hash::Md5(v) | Hash::Sha1(v) | Hash::Sha256(v) => v,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DlItem {
    pub url: String,
    pub path: PathBuf,
    pub size: Option<u64>,
    pub hash: Option<Hash>,
    /// « mod », « library », « asset », « java »… (pour les journaux).
    #[allow(dead_code)]
    pub kind: &'static str,
}

/// Calcul d'empreinte incrémental, quel que soit l'algorithme.
enum Hasher {
    Md5(md5::Md5),
    Sha1(sha1::Sha1),
    Sha256(sha2::Sha256),
}

impl Hasher {
    fn new(algo: &str) -> Self {
        match algo {
            "sha1" => Hasher::Sha1(sha1::Sha1::new()),
            "sha256" => Hasher::Sha256(sha2::Sha256::new()),
            _ => Hasher::Md5(md5::Md5::new()),
        }
    }
    fn update(&mut self, data: &[u8]) {
        match self {
            Hasher::Md5(h) => h.update(data),
            Hasher::Sha1(h) => h.update(data),
            Hasher::Sha256(h) => h.update(data),
        }
    }
    fn finish(self) -> String {
        match self {
            Hasher::Md5(h) => hex::encode(h.finalize()),
            Hasher::Sha1(h) => hex::encode(h.finalize()),
            Hasher::Sha256(h) => hex::encode(h.finalize()),
        }
    }
}

pub fn hash_file(path: &Path, algo: &str) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Hasher::new(algo);
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finish())
}

// ---------------------------------------------------------------------------
// Mémoire des empreintes déjà calculées.

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IndexEntry {
    size: u64,
    mtime: u64,
    algo: String,
    hash: String,
}

#[derive(Default)]
pub struct FileIndex {
    entries: Mutex<HashMap<String, IndexEntry>>,
    dirty: std::sync::atomic::AtomicBool,
}

fn mtime_of(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

impl FileIndex {
    fn file() -> PathBuf {
        paths::launcher_dir().join("file-index.json")
    }

    pub fn load() -> Arc<Self> {
        let entries = std::fs::read_to_string(Self::file())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Arc::new(Self { entries: Mutex::new(entries), dirty: Default::default() })
    }

    pub fn save(&self) {
        if !self.dirty.swap(false, Ordering::SeqCst) {
            return;
        }
        let text = {
            let e = self.entries.lock();
            serde_json::to_string(&*e).unwrap_or_default()
        };
        let path = Self::file();
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }

    pub fn clear(&self) {
        self.entries.lock().clear();
        self.dirty.store(true, Ordering::SeqCst);
    }

    /// Empreinte du fichier, depuis la mémoire si le fichier n'a pas bougé, sinon recalculée.
    fn hash_of(&self, path: &Path, meta: &std::fs::Metadata, algo: &str, trust_cache: bool) -> std::io::Result<String> {
        let key = paths::path_key(path);
        let (size, mtime) = (meta.len(), mtime_of(meta));
        if trust_cache {
            if let Some(e) = self.entries.lock().get(&key) {
                if e.size == size && e.mtime == mtime && e.algo == algo && mtime != 0 {
                    return Ok(e.hash.clone());
                }
            }
        }
        let hash = hash_file(path, algo)?;
        self.remember(path, meta, algo, &hash);
        Ok(hash)
    }

    fn remember(&self, path: &Path, meta: &std::fs::Metadata, algo: &str, hash: &str) {
        self.entries.lock().insert(
            paths::path_key(path),
            IndexEntry { size: meta.len(), mtime: mtime_of(meta), algo: algo.to_string(), hash: hash.to_string() },
        );
        self.dirty.store(true, Ordering::SeqCst);
    }
}

/// Retire les doublons (même fichier de destination), par exemple les ressources de Minecraft
/// qui partagent la même empreinte.
pub fn dedupe(items: Vec<DlItem>) -> Vec<DlItem> {
    let mut seen = std::collections::HashSet::new();
    items.into_iter().filter(|i| seen.insert(paths::path_key(&i.path))).collect()
}

/// Le fichier est-il présent et conforme ?
pub fn is_valid(item: &DlItem, index: &FileIndex, deep: bool) -> bool {
    let meta = match std::fs::metadata(&item.path) {
        Ok(m) if m.is_file() => m,
        _ => return false,
    };
    if let Some(size) = item.size {
        if meta.len() != size {
            return false;
        }
    }
    match &item.hash {
        None => true,
        Some(h) => match index.hash_of(&item.path, &meta, h.algo(), !deep) {
            Ok(v) => v.eq_ignore_ascii_case(h.value()),
            Err(_) => false,
        },
    }
}

// ---------------------------------------------------------------------------
// Progression.

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DlProgress {
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub done_files: usize,
    pub total_files: usize,
    /// Octets par seconde (moyenne glissante).
    pub speed: u64,
}

pub type ProgressFn = Arc<dyn Fn(DlProgress) + Send + Sync>;

/// Vérifie une liste de fichiers et renvoie ceux qu'il faut (re)télécharger.
pub async fn verify(
    items: Vec<DlItem>,
    index: Arc<FileIndex>,
    deep: bool,
    cancel: &CancellationToken,
    on_progress: impl Fn(usize, usize) + Send + Sync + 'static,
) -> AppResult<Vec<DlItem>> {
    let items = dedupe(items);
    let total = items.len();
    let done = Arc::new(AtomicUsize::new(0));
    let on_progress = Arc::new(on_progress);
    let results: Vec<Option<DlItem>> = stream::iter(items.into_iter().map(|item| {
        let index = index.clone();
        let done = done.clone();
        let on_progress = on_progress.clone();
        let cancel = cancel.clone();
        async move {
            if cancel.is_cancelled() {
                return None;
            }
            let ok = tokio::task::spawn_blocking({
                let item = item.clone();
                move || is_valid(&item, &index, deep)
            })
            .await
            .unwrap_or(false);
            let n = done.fetch_add(1, Ordering::Relaxed) + 1;
            if n % 64 == 0 || n == total {
                on_progress(n, total);
            }
            (!ok).then_some(item)
        }
    }))
    .buffer_unordered(16)
    .collect()
    .await;
    if cancel.is_cancelled() {
        return Err(AppError::cancelled());
    }
    index.save();
    Ok(results.into_iter().flatten().collect())
}

/// Télécharge tous les éléments (déjà filtrés par `verify`).
pub async fn download_all(
    client: &reqwest::Client,
    items: Vec<DlItem>,
    index: Arc<FileIndex>,
    cancel: &CancellationToken,
    on_progress: ProgressFn,
) -> AppResult<()> {
    let items = dedupe(items);
    if items.is_empty() {
        return Ok(());
    }
    let total_files = items.len();
    let total_bytes = Arc::new(AtomicU64::new(items.iter().map(|i| i.size.unwrap_or(0)).sum()));
    let done_bytes = Arc::new(AtomicU64::new(0));
    let done_files = Arc::new(AtomicUsize::new(0));
    let first_error: Arc<Mutex<Option<AppError>>> = Arc::new(Mutex::new(None));
    let inner_cancel = cancel.child_token();

    // Émission régulière de la progression avec la vitesse.
    let ticker = {
        let (done_bytes, total_bytes, done_files) = (done_bytes.clone(), total_bytes.clone(), done_files.clone());
        let on_progress = on_progress.clone();
        let stop = inner_cancel.clone();
        tokio::spawn(async move {
            let mut samples: std::collections::VecDeque<(Instant, u64)> = Default::default();
            loop {
                let now = Instant::now();
                let bytes = done_bytes.load(Ordering::Relaxed);
                samples.push_back((now, bytes));
                while samples.len() > 2 && now.duration_since(samples.front().unwrap().0) > Duration::from_secs(3) {
                    samples.pop_front();
                }
                let (t0, b0) = *samples.front().unwrap();
                let dt = now.duration_since(t0).as_secs_f64();
                let speed = if dt > 0.2 { ((bytes.saturating_sub(b0)) as f64 / dt) as u64 } else { 0 };
                on_progress(DlProgress {
                    done_bytes: bytes,
                    total_bytes: total_bytes.load(Ordering::Relaxed).max(bytes),
                    done_files: done_files.load(Ordering::Relaxed),
                    total_files,
                    speed,
                });
                tokio::select! {
                    _ = stop.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_millis(150)) => {}
                }
            }
        })
    };

    // Gros fichiers d'abord : la barre avance de façon plus régulière.
    let mut items = items;
    items.sort_by_key(|i| std::cmp::Reverse(i.size.unwrap_or(0)));

    stream::iter(items.into_iter().map(|item| {
        let client = client.clone();
        let index = index.clone();
        let done_bytes = done_bytes.clone();
        let total_bytes = total_bytes.clone();
        let done_files = done_files.clone();
        let first_error = first_error.clone();
        let cancel = inner_cancel.clone();
        async move {
            if cancel.is_cancelled() {
                return;
            }
            match download_one(&client, &item, &index, &done_bytes, &total_bytes, &cancel).await {
                Ok(()) => {
                    done_files.fetch_add(1, Ordering::Relaxed);
                }
                Err(e) => {
                    let mut slot = first_error.lock();
                    if slot.is_none() {
                        *slot = Some(e);
                    }
                    cancel.cancel();
                }
            }
        }
    }))
    .buffer_unordered(12)
    .collect::<Vec<()>>()
    .await;

    inner_cancel.cancel();
    let _ = ticker.await;
    index.save();

    if cancel.is_cancelled() {
        return Err(AppError::cancelled());
    }
    if let Some(e) = first_error.lock().take() {
        return Err(e);
    }
    on_progress(DlProgress {
        done_bytes: done_bytes.load(Ordering::Relaxed),
        total_bytes: total_bytes.load(Ordering::Relaxed),
        done_files: total_files,
        total_files,
        speed: 0,
    });
    Ok(())
}

fn file_label(item: &DlItem) -> String {
    item.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| item.url.clone())
}

async fn download_one(
    client: &reqwest::Client,
    item: &DlItem,
    index: &FileIndex,
    done_bytes: &AtomicU64,
    total_bytes: &AtomicU64,
    cancel: &CancellationToken,
) -> AppResult<()> {
    const ATTEMPTS: u32 = 5;
    let mut last = String::new();
    for attempt in 1..=ATTEMPTS {
        if cancel.is_cancelled() {
            return Err(AppError::cancelled());
        }
        let mut counted = 0u64;
        let res = attempt_download(client, item, index, done_bytes, total_bytes, &mut counted, cancel).await;
        match res {
            Ok(()) => return Ok(()),
            Err(Failure::Cancelled) => return Err(AppError::cancelled()),
            Err(Failure::Fatal(e)) => {
                done_bytes.fetch_sub(counted, Ordering::Relaxed);
                return Err(e);
            }
            Err(Failure::Retry(msg)) => {
                done_bytes.fetch_sub(counted, Ordering::Relaxed);
                tracing::warn!("{} : essai {attempt}/{ATTEMPTS} échoué : {msg}", item.url);
                last = msg;
                if attempt < ATTEMPTS {
                    let wait = Duration::from_millis(700 * 2u64.pow(attempt - 1));
                    tokio::select! {
                        _ = cancel.cancelled() => return Err(AppError::cancelled()),
                        _ = tokio::time::sleep(wait) => {}
                    }
                }
            }
        }
    }
    Err(AppError::network(tr!("Le téléchargement de « {} » a échoué", "Downloading “{}” failed", file_label(item)), last))
}

enum Failure {
    Cancelled,
    Retry(String),
    Fatal(AppError),
}

async fn attempt_download(
    client: &reqwest::Client,
    item: &DlItem,
    index: &FileIndex,
    done_bytes: &AtomicU64,
    total_bytes: &AtomicU64,
    counted: &mut u64,
    cancel: &CancellationToken,
) -> Result<(), Failure> {
    let dir = item.path.parent().ok_or_else(|| Failure::Fatal(AppError::other(tr!("Chemin invalide", "Invalid path"), "")))?;
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(|e| Failure::Fatal(AppError::io(tr!("Création d'un dossier impossible", "Couldn't create a folder"), e)))?;

    let req = client.get(&item.url).timeout(Duration::from_secs(60 * 30));
    let res = tokio::select! {
        _ = cancel.cancelled() => return Err(Failure::Cancelled),
        r = tokio::time::timeout(Duration::from_secs(25), req.send()) => r,
    };
    let res = match res {
        Err(_) => return Err(Failure::Retry(tr!("pas de réponse du serveur", "no response from the server"))),
        Ok(Err(e)) => return Err(Failure::Retry(e.to_string())),
        Ok(Ok(r)) => r,
    };
    let status = res.status();
    if status == reqwest::StatusCode::NOT_FOUND || status == reqwest::StatusCode::FORBIDDEN {
        return Err(Failure::Fatal(AppError::new(
            "missing-file",
            tr!("Fichier introuvable", "File not found"),
            tr!(
                "Le fichier « {} » n'est pas disponible sur le serveur de téléchargement (erreur {}). Prévenez l'équipe LunarCraft.",
                "The file “{}” isn't available on the download server (error {}). Let the LunarCraft team know.",
                file_label(item),
                status.as_u16()
            ),
        )));
    }
    if !status.is_success() {
        return Err(Failure::Retry(format!("HTTP {status}")));
    }
    if item.size.is_none() {
        if let Some(len) = res.content_length() {
            total_bytes.fetch_add(len, Ordering::Relaxed);
        }
    }

    let part = {
        // Nom unique par essai : deux téléchargements ne partagent jamais le même fichier temporaire.
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let mut name = item.path.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".{}-{n}.lcpart", std::process::id()));
        item.path.with_file_name(name)
    };
    let mut file = tokio::fs::File::create(&part)
        .await
        .map_err(|e| Failure::Fatal(AppError::io(tr!("Écriture impossible", "Couldn't write a file"), e)))?;
    let mut hasher = item.hash.as_ref().map(|h| Hasher::new(h.algo()));
    let mut written = 0u64;
    let mut body = res.bytes_stream();

    let result: Result<(), Failure> = async {
        loop {
            let next = tokio::select! {
                _ = cancel.cancelled() => return Err(Failure::Cancelled),
                n = tokio::time::timeout(Duration::from_secs(30), body.next()) => n,
            };
            let chunk = match next {
                Err(_) => return Err(Failure::Retry(tr!("connexion bloquée (aucune donnée reçue depuis 30 s)", "connection stalled (no data received for 30 s)"))),
                Ok(None) => break,
                Ok(Some(Err(e))) => return Err(Failure::Retry(e.to_string())),
                Ok(Some(Ok(c))) => c,
            };
            if let Some(h) = hasher.as_mut() {
                h.update(&chunk);
            }
            file.write_all(&chunk)
                .await
                .map_err(|e| Failure::Fatal(AppError::io(tr!("Écriture impossible", "Couldn't write a file"), e)))?;
            written += chunk.len() as u64;
            *counted += chunk.len() as u64;
            done_bytes.fetch_add(chunk.len() as u64, Ordering::Relaxed);
        }
        file.flush().await.map_err(|e| Failure::Fatal(AppError::io(tr!("Écriture impossible", "Couldn't write a file"), e)))?;
        file.sync_all().await.map_err(|e| Failure::Fatal(AppError::io(tr!("Écriture impossible", "Couldn't write a file"), e)))?;
        Ok(())
    }
    .await;
    drop(file);

    if let Err(e) = result {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(e);
    }
    if let Some(size) = item.size {
        if written != size {
            let _ = tokio::fs::remove_file(&part).await;
            return Err(Failure::Retry(tr!("taille reçue {written} au lieu de {size}", "received {written} bytes instead of {size}")));
        }
    }
    let actual = hasher.map(Hasher::finish);
    if let (Some(expected), Some(actual)) = (&item.hash, &actual) {
        if !actual.eq_ignore_ascii_case(expected.value()) {
            let _ = tokio::fs::remove_file(&part).await;
            return Err(Failure::Retry(tr!("fichier reçu abîmé (empreinte différente)", "received file is damaged (checksum mismatch)")));
        }
    }
    replace_file(&part, &item.path).await.map_err(|e| Failure::Fatal(AppError::io(tr!("Remplacement d'un fichier impossible", "Couldn't replace a file"), e)))?;
    if let (Some(h), Some(actual)) = (&item.hash, actual) {
        if let Ok(meta) = std::fs::metadata(&item.path) {
            index.remember(&item.path, &meta, h.algo(), &actual);
        }
    }
    Ok(())
}

/// Remplace `to` par `from`, avec quelques essais (antivirus qui bloque le fichier un instant).
pub async fn replace_file(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut last = None;
    for i in 0..6 {
        match tokio::fs::rename(from, to).await {
            Ok(()) => return Ok(()),
            Err(e) => {
                last = Some(e);
                tokio::time::sleep(Duration::from_millis(150 * (i + 1))).await;
            }
        }
    }
    let _ = tokio::fs::remove_file(from).await;
    Err(last.unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes() {
        let p = std::env::temp_dir().join(format!("lc-hash-{}", std::process::id()));
        std::fs::write(&p, b"abc").unwrap();
        assert_eq!(hash_file(&p, "md5").unwrap(), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(hash_file(&p, "sha1").unwrap(), "a9993e364706816aba3e25717850c26c9cd0d89d");
        let idx = FileIndex::default();
        let item = DlItem {
            url: String::new(),
            path: p.clone(),
            size: Some(3),
            hash: Some(Hash::Md5("900150983CD24FB0D6963F7D28E17F72".into())),
            kind: "file",
        };
        assert!(is_valid(&item, &idx, false));
        let bad = DlItem { hash: Some(Hash::Md5("00".repeat(16))), ..item.clone() };
        assert!(!is_valid(&bad, &idx, false));
        let wrong_size = DlItem { size: Some(4), ..item };
        assert!(!is_valid(&wrong_size, &idx, false));
        let _ = std::fs::remove_file(&p);
    }
}
