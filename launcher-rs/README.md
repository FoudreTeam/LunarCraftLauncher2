# LunarCraft Launcher 3 (Rust + Tauri)

Nouveau launcher de LunarCraft. Tout le moteur est en Rust (téléchargements, vérifications,
Java, comptes Microsoft, lancement), l'interface est une page web légère affichée par
WebView2 (déjà présent sur Windows 10/11).

## Développer

Prérequis (une seule fois) : Rust (`winget install Rustlang.Rustup`) et les Build Tools C++ de Visual Studio.

```powershell
cd launcher-rs\src-tauri
cargo test           # tests du moteur
cargo run            # lance le launcher (mode développement)
```

Pour fabriquer l'installeur sur son PC (facultatif, la CI le fait) :

```powershell
cargo install tauri-cli --version "^2" --locked
cd launcher-rs
cargo tauri build --bundles nsis
```

Variables utiles en développement :

| Variable | Effet |
|---|---|
| `LUNARCRAFT_LAUNCHER_DIR=E:\lc-test\launcher` | Utilise un autre dossier de réglages/comptes (tests sans toucher à sa vraie installation). |
| `LUNARCRAFT_AUTOLAUNCH=1` | (build de développement uniquement) lance le jeu tout seul au démarrage. |
| `LUNARCRAFT_LOG=debug` | Journaux plus détaillés. |

## Organisation

```
src-tauri/src/
  lib.rs        commandes appelées par l'interface
  launch.rs     parcours « Jouer » : compte → fichiers → Java → mods → lancement
  distro.rs     distribution.json (même format qu'avant, maj-distribution.py marche toujours)
  mojang.rs     fichiers de Minecraft (version, bibliothèques, ressources, natives)
  download.rs   vérification (MD5/SHA-1/SHA-256) et téléchargements parallèles avec reprise
  mods.rs       dossier mods : uniquement les mods du distro, le reste est supprimé
  java.rs       Java fourni par le launcher (Temurin, version demandée par Minecraft)
  auth.rs       comptes Microsoft (même application Azure que l'ancien launcher)
  config.rs     réglages + import automatique de l'ancien config.json
  updater.rs    mise à jour du launcher (même flux latest.yml que l'ancien)
  reinstall.rs  réinstallation propre
  status.rs     joueurs connectés / ping du serveur
  news.rs       annonces RSS
ui/             interface (HTML/CSS/JS, sans étape de compilation)
```

## Ce qui change pour les joueurs

- **Mods** : ils sont copiés dans `instances/<serveur>/mods`, comme un Minecraft normal. Plus
  d'arguments `--fml.modLists`. À chaque lancement, tout jar du dossier mods qui n'est pas dans
  le distro est supprimé. Les mods déjà téléchargés par l'ancien launcher (`common/modstore`)
  sont récupérés au lieu d'être retéléchargés, puis l'ancien dossier est supprimé.
- **Java** : le launcher utilise toujours son propre Java (celui de l'ancien launcher est réutilisé
  s'il est de la bonne version).
- **Comptes et réglages** : importés automatiquement de l'ancien launcher au premier démarrage.

## Publier une version

0. (Une seule fois) copier `ci/launcher-rs.yml` dans `.github/workflows/` à la racine du dépôt.
   Conseillé aussi : dans `.github/workflows/build.yml` (ancien launcher), remplacer `on: push` par
   `on: { push: { paths-ignore: ['launcher-rs/**'] } }` pour ne plus reconstruire l'ancien launcher
   à chaque modification du nouveau.
1. Monter la version dans `src-tauri/Cargo.toml` **et** `src-tauri/tauri.conf.json` (identiques,
   et plus grandes que la dernière version publiée, ex. `3.0.1`).
2. Pousser sur GitHub, puis onglet **Actions → Launcher Rust → Run workflow**.
3. Une release en **brouillon** est créée avec `LunarCraft-Launcher-setup-<version>.exe`,
   `latest.yml`, l'AppImage + `latest-linux.yml` et le DMG macOS (Intel et Apple Silicon) + `latest-mac.yml`. La publier : tous les launchers se mettent à jour.

Compatibilité : l'ancien launcher (Electron, 2.x) lit le même `latest.yml`. Quand la 3.0.0 est
publiée, il la télécharge et lance son installeur, qui désinstalle proprement l'ancien launcher
(comptes et fichiers du jeu conservés) et installe le nouveau. Ensuite, le nouveau launcher se met
à jour tout seul par le même mécanisme.

Une fois la 3.0.0 publiée, l'ancien workflow `build.yml` (Electron) n'est plus utile.

## macOS

- Le DMG est universel (Mac Intel et Apple Silicon). Java (Temurin) et les bibliothèques natives
  de Minecraft sont choisis automatiquement selon le processeur.
- L'application n'est pas signée par un compte développeur Apple : au premier lancement, faire
  clic droit sur l'application → **Ouvrir** (ou Réglages Système → Confidentialité et sécurité →
  « Ouvrir quand même »). Une signature Apple (99 $/an) supprimerait cet avertissement.
- Mises à jour : le launcher télécharge le nouveau DMG et l'ouvre ; il suffit de glisser
  l'application dans Applications.

## Watchdog AntiCheat et les mods intégrés (« jar-in-jar »)

Watchdog envoie au serveur, pour chaque mod, `MD5(taille du fichier)-modid`. Pour les mods
intégrés dans un autre jar (cumulus_menus, nitrogen_internals, cryptic_registry,
puzzlesaccessapi, mixinsquared…), le « fichier » n'existe pas sur le disque : Watchdog mesure
alors la taille du **dossier de travail du jeu**. Sous Windows elle vaut toujours 0
(`CFCD208495D565EF66E7DFF9F98764DA-<modid>`), sous macOS et Linux elle dépend du dossier :
les joueurs Mac/Linux sont donc refusés pour ces 5 mods, quel que soit le launcher.
