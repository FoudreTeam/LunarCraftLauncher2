//! Informations sur la machine (mémoire disponible pour Minecraft).

use std::sync::OnceLock;

fn total_ram_mb_inner() -> u64 {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    (sys.total_memory() / 1024 / 1024).max(1024)
}

pub fn total_ram_mb() -> u64 {
    static TOTAL: OnceLock<u64> = OnceLock::new();
    *TOTAL.get_or_init(total_ram_mb_inner)
}

/// Mémoire qu'on peut donner au jeu au maximum : on laisse au moins 2 Go au système.
pub fn max_allocatable_ram_mb() -> u32 {
    let total = total_ram_mb();
    total.saturating_sub(2048).max(2048).min(32768) as u32
}

/// Mémoire conseillée pour le modpack LunarCraft selon la machine.
pub fn recommended_ram_mb() -> u32 {
    let total = total_ram_mb();
    let mb = if total >= 15_000 {
        6144
    } else if total >= 11_000 {
        5120
    } else if total >= 7_500 {
        4096
    } else {
        3072
    };
    mb.min(max_allocatable_ram_mb())
}

pub fn os_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    }
}

/// Architecture au format des bibliothèques natives Mojang.
pub fn arch_name() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86") {
        "x86"
    } else {
        "x64"
    }
}

pub fn classpath_separator() -> &'static str {
    if cfg!(windows) {
        ";"
    } else {
        ":"
    }
}
