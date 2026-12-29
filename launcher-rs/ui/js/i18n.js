// Traductions du launcher (français / anglais).
//
// Réglage « Langue » : « system » (par défaut), « fr » ou « en ».
// En mode système, toute langue francophone (fr, fr-FR, fr-CA, fr-BE, fr-CH…) donne le
// français, toutes les autres donnent l'anglais.

const plural = (n, one, many) => (Math.abs(n) >= 2 ? many : one);
const pluralEn = (n, one, many) => (Math.abs(n) === 1 ? one : many);

const fr = {
    // Fenêtre
    'win.min': 'Réduire',
    'win.max': 'Agrandir',
    'win.close': 'Fermer',

    // Navigation
    'nav.home': 'Accueil',
    'nav.news': 'Actualités',
    'nav.mods': 'Mods',
    'nav.settings': 'Réglages',
    'nav.account': 'Compte',

    // Écran de chargement
    'splash.1': 'Réveil de la lune…',
    'splash.2': 'Lecture du ciel étoilé…',
    'splash.3': 'Contact avec le serveur…',
    'splash.4': 'Alignement des étoiles…',
    'splash.5': 'Préparation du launcher…',
    'splash.offline': 'Mode hors ligne',
    'splash.ready': 'Bonne nuit sur LunarCraft ✦',
    'common.retry': 'Réessayer',

    // Connexion
    'login.title': 'Bienvenue sur <em>LunarCraft</em>',
    'login.lead': 'Connectez-vous avec le compte Microsoft qui possède Minecraft.',
    'login.leadAdd': 'Ajoutez un autre compte Microsoft qui possède Minecraft.',
    'login.button': 'Se connecter avec Microsoft',
    'login.opening': 'Fenêtre Microsoft ouverte…',
    'login.blankRetry': 'La page de Microsoft est restée blanche, nouvel essai…',
    'login.webview': 'Réinstaller WebView2',
    'login.logs': 'Journaux',
    'login.note': 'Votre mot de passe est saisi chez Microsoft, jamais dans le launcher.',
    'login.back': 'Retour',
    'login.welcome': n => `Bienvenue, ${n.name} !`,
    'step.msToken': 'Connexion à Microsoft',
    'step.xbl': 'Connexion à Xbox Live',
    'step.xsts': 'Autorisation Xbox',
    'step.mcToken': 'Connexion à Minecraft',
    'step.mcProfile': 'Récupération du profil',
    'step.retry': p => `nouvel essai (${p.attempt}/3)`,
    'step.retryShort': ' (nouvel essai)',

    // Comptes
    'acc.microsoft': 'Compte Microsoft',
    'acc.selected': p => `Compte ${p.name} sélectionné`,
    'acc.playing': 'En jeu',
    'acc.add': 'Ajouter un compte',
    'acc.manage': 'Gérer les comptes',
    'acc.expiredTitle': 'Session expirée',
    'acc.expiredOf': p => `La session de ${p.name} a expiré`,
    'acc.expiredYour': 'Votre session a expiré',
    'acc.expiredBody': p => `${p.who}. Reconnectez-vous pour continuer à jouer.`,
    'acc.later': 'Plus tard',
    'acc.relogin': 'Se reconnecter',

    // Accueil
    'home.kicker': p => `Serveur moddé · Minecraft ${p.version}`,
    'home.play': 'Jouer',
    'home.playing': 'En jeu',
    'home.options': 'Options du jeu',
    'home.loader': p => `Forge ${p.version}`,
    'home.mods': p => `${p.n} mods`,
    'home.statusConnecting': 'Connexion au serveur…',
    'home.statusOnline': p => `En ligne · ${p.n} / ${p.max} ${plural(p.n, 'joueur', 'joueurs')}`,
    'home.statusOffline': 'Serveur hors ligne',
    'home.statusUnknown': 'État inconnu',
    'home.allNews': 'Toutes les actualités',
    'w.news': 'Annonces',
    'w.seeAll': 'Tout voir',
    'w.online': 'En ligne',
    'w.offline': 'Hors ligne',
    'w.connecting': 'Connexion…',
    'w.unknown': 'État inconnu',
    'w.of': p => `sur ${p.max} ${plural(p.max, 'joueur', 'joueurs')}`,
    'w.players': p => `${plural(p.n, 'joueur connecté', 'joueurs connectés')}`,
    'home.noNewsCard': 'Pas encore d\'annonce',

    // Lancement
    'play.ready': 'Prêt à jouer',
    'play.readySub': 'La lune vous attend.',
    'play.firstLaunch': 'Premier lancement : le jeu sera téléchargé (environ 1 Go).',
    'play.others': p => `${p.n} ${plural(p.n, 'partie', 'parties')} en cours avec un autre compte.`,
    'play.ingame': 'En jeu',
    'play.ingameSub': p => `${p.name} joue sur LunarCraft ✦ Choisissez un autre compte pour lancer une autre partie.`,
    'play.thisAccount': 'Ce compte',
    'play.preparing': 'Préparation',
    'play.starting': 'Minecraft démarre',
    'play.startingSub': 'La fenêtre du jeu va s\'ouvrir dans un instant…',
    'play.cancel': 'Annuler',
    'play.cancelling': 'Annulation…',
    'play.cancelled': 'Lancement annulé',
    'play.log': 'Journal du jeu',
    'play.eta': p => `encore ${p.t}`,
    'play.javaSettings': 'Réglages Java',
    'play.close': 'Fermer',
    'play.ok': 'Compris',


    // Plantage
    'crash.title': 'Le jeu s\'est arrêté',
    'crash.titleOf': p => `Le jeu de ${p.name} s'est arrêté`,
    'crash.body': p => `Minecraft s'est arrêté de manière inattendue${p.code != null ? ` (code ${p.code})` : ''}.`,
    'crash.quick': 'Il s\'est fermé peu après son démarrage : des fichiers du client sont peut-être abîmés. Une réinstallation propre règle la plupart de ces problèmes.',
    'crash.later': 'Si le problème se répète, une réinstallation propre peut aider. Le rapport de plantage contient les détails.',
    'crash.report': 'Voir le rapport',
    'crash.copy': 'Copier le journal',
    'crash.copied': 'Journal copié',
    'log.title': 'Journal du jeu',
    'log.titleOf': p => `Journal du jeu · ${p.name}`,
    'log.folder': 'Dossier des journaux',

    // Actualités
    'news.title': 'Actualités',
    'news.lead': 'Les dernières annonces de l\'équipe LunarCraft.',
    'news.refresh': 'Actualiser',
    'news.new': 'NOUVEAU',
    'news.empty': 'Aucune annonce pour le moment.',
    'news.error': 'Impossible de charger les annonces.',
    'news.open': 'Ouvrir dans le navigateur',
    'news.read': 'Lire',

    // Mods
    'mods.title': 'Mods',
    'mods.lead': p => `${p.n} mods sont installés automatiquement. Les mods qui ne font pas partie du serveur sont retirés du dossier mods à chaque lancement.`,
    'mods.optional': 'Mods optionnels',
    'mods.none': 'Aucun mod optionnel pour ce serveur.',
    'mods.openFolder': 'Ouvrir le dossier mods',

    // Mise à jour du launcher
    'upd.pill': p => `Mise à jour ${p.version}`,
    'upd.pillShort': 'Mise à jour',
    'upd.install': 'Installer la mise à jour',
    'upd.upToDate': 'Le launcher est à jour',
    'upd.defaultNotes': 'Améliorations et corrections.',
    'upd.body': p => `Une nouvelle version du launcher est disponible${p.size ? ` (${p.size})` : ''}. Elle s'installe en quelques secondes, puis le launcher redémarre tout seul.`,
    'upd.later': 'Plus tard',
    'upd.now': 'Installer maintenant',
    'upd.waitGame': 'Attendez la fin de la partie pour mettre à jour',
    'upd.downloading': 'Téléchargement…',
    'upd.downloadingPct': p => `Téléchargement ${p.pct}%`,

    // Réinstallation
    're.title': 'Réinstaller le client ?',
    're.body': p => `Les fichiers du client seront supprimés puis retéléchargés au prochain lancement :\n${p.dir}\n\nVos captures d'écran et réglages du jeu (touches, graphismes) seront perdus. Vos comptes et les réglages du launcher sont conservés.`,
    're.cancel': 'Annuler',
    're.confirm': 'Supprimer et réinstaller',
    're.deleting': 'Suppression…',
    're.doneTitle': 'Client supprimé',
    're.doneBody': 'Les fichiers du client ont été supprimés. Lancez le jeu pour tout retélécharger (cela peut prendre quelques minutes).',
    're.launch': 'Lancer le jeu',
    're.button': 'Réinstallation propre',

    // Réglages
    'set.title': 'Réglages',
    'set.version': p => `Version ${p.v}`,
    'tab.account': 'Comptes',
    'tab.game': 'Jeu',
    'tab.java': 'Mémoire & Java',
    'tab.mods': 'Mods',
    'tab.launcher': 'Launcher',
    'tab.about': 'À propos',
    'tab.access': 'Accessibilité',
    'set.a.lead': 'Pour lire et utiliser le launcher plus facilement.',
    'set.a.size': 'Taille du texte et de l\'interface',
    'set.a.sizeDesc': 'Agrandit tout le launcher. S\'ajoute à la taille du texte réglée dans Windows.',
    'set.a.keys': 'Raccourcis : Ctrl + pour agrandir, Ctrl − pour réduire, Ctrl 0 pour revenir à 100 %.',
    'set.a.sizeToast': p => `Taille de l'interface : ${p.v} %`,
    'set.a.hc': 'Interface plus lisible',
    'set.a.hcDesc': 'Fonds opaques et contrastes renforcés à la place des effets de verre transparent.',

    'set.acc.lead': 'Le compte sélectionné est utilisé pour jouer. Vous pouvez en ajouter plusieurs.',
    'set.acc.selected': 'Sélectionné',
    'set.acc.use': 'Utiliser',
    'set.acc.logout': 'Se déconnecter',
    'set.acc.logoutTitle': p => `Déconnecter ${p.name} ?`,
    'set.acc.logoutBody': 'Le compte sera retiré du launcher. Vous pourrez le rajouter à tout moment.',
    'set.acc.logoutBtn': 'Déconnecter',

    'set.game.lead': 'Affichage et comportement de Minecraft.',
    'set.game.size': 'Taille de la fenêtre',
    'set.game.sizeDesc': 'Utilisée quand le plein écran est désactivé.',
    'set.game.fullscreen': 'Plein écran',
    'set.game.fullscreenDesc': 'Démarrer Minecraft en plein écran.',
    'set.game.autoConnect': 'Connexion automatique',
    'set.game.autoConnectDesc': 'Rejoindre directement le serveur au lancement (si le serveur l\'autorise).',
    'set.game.hide': 'Réduire le launcher pendant le jeu',
    'set.game.hideDesc': 'Le launcher se range quand la fenêtre du jeu s\'ouvre, et revient quand vous quittez.',
    'set.game.folders': 'Dossiers du jeu',
    'set.game.openFolder': 'Ouvrir un dossier',
    'set.game.openFolderDesc': 'Captures d\'écran, journaux, rapports de plantage…',
    'set.game.screenshots': 'Captures',
    'set.game.logs': 'Journaux',
    'set.game.game': 'Jeu',

    'set.java.lead': p => `Votre ordinateur a ${p.gb} Go de mémoire.`,
    'set.java.max': 'Mémoire maximale',
    'set.java.min': 'Mémoire au démarrage',
    'set.java.reco': '▲ conseillé',
    'set.java.java': 'Java',
    'set.java.bundled': 'Java fourni par le launcher (recommandé)',
    'set.java.bundledDesc': 'La bonne version de Java est téléchargée et utilisée automatiquement.',
    'set.java.custom': 'Java personnalisé',
    'set.java.customDesc': 'Pour les utilisateurs avancés. Minecraft 1.20.1 demande Java 17.',
    'set.java.path': 'Chemin vers javaw.exe',
    'set.java.browse': 'Parcourir',
    'set.java.pick': 'Choisir Java',
    'set.java.args': 'Arguments Java',
    'set.java.argsPh': 'Laissez vide pour les réglages optimisés du launcher',
    'set.java.argsDesc': 'Un argument par ligne. À ne modifier que si vous savez ce que vous faites.',

    'set.l.lead': 'Langue, emplacement des fichiers et dépannage.',
    'set.l.language': 'Langue',
    'set.l.languageDesc': 'Langue de l\'interface du launcher.',
    'set.l.langSystem': p => `Langue du système (${p.lang})`,
    'set.l.langFr': 'Français',
    'set.l.langEn': 'English',
    'set.l.dir': 'Dossier du jeu',
    'set.l.dirDesc': 'Tous les fichiers de Minecraft, de Java et des mods sont stockés ici.',
    'set.l.change': 'Changer',
    'set.l.pickDir': 'Choisir le dossier du jeu',
    'set.l.dirChanged': 'Dossier du jeu modifié',
    'set.l.default': 'Par défaut',
    'set.l.open': 'Ouvrir',
    'set.l.calm': 'Animations réduites',
    'set.l.calmDesc': 'Moins d\'animations, pour les ordinateurs modestes.',
    'set.l.beta': 'Versions bêta du launcher',
    'set.l.betaDesc': 'Recevoir les mises à jour de test avant tout le monde.',
    'set.l.trouble': 'Dépannage',
    'set.l.verify': 'Vérification complète',
    'set.l.verifyDesc': 'Au prochain lancement, chaque fichier est relu et comparé au serveur (plus long).',
    'set.l.schedule': 'Programmer',
    'set.l.scheduled': 'Le prochain lancement vérifiera chaque fichier',
    'set.l.reinstall': 'Réinstallation propre',
    'set.l.reinstallDesc': 'Supprime entièrement les fichiers du client pour tout retélécharger. À utiliser si le jeu plante sans raison. Vos comptes sont conservés.',
    'set.l.reinstallBtn': 'Réinstaller le client',
    'set.l.logs': 'Journaux du launcher',
    'set.l.logsDesc': 'Utiles si vous devez signaler un problème.',

    'set.about.engine': p => `Version ${p.v} · moteur Rust`,
    'set.about.available': p => `Version ${p.v} disponible`,
    'set.about.updates': 'Mises à jour',
    'set.about.availableDesc': 'Installez-la en un clic, le launcher redémarre tout seul.',
    'set.about.autoDesc': 'Le launcher se met à jour automatiquement.',
    'set.about.install': 'Installer',
    'set.about.check': 'Rechercher',
    'set.about.checking': 'Recherche…',
    'set.about.legal': 'LunarCraft © 2023-2026 FoudreTeam, Foudremagic. Minecraft est une marque de Mojang AB, ce launcher n\'est pas affilié à Mojang ni à Microsoft.',

    'err.title': 'Erreur',

    // Unités
    'unit.mb': 'Mo',
    'unit.gb': 'Go',
    'unit.s': 's',
    'unit.min': 'min',
    'unit.h': 'h',

    // Mini launcher
    'boot.title': 'LunarCraft',
    'boot.starting': 'Démarrage…',
    'boot.checking': 'Recherche de mises à jour…',
    'boot.downloading': p => `Mise à jour ${p.version} : téléchargement…`,
    'boot.installing': p => `Installation de la version ${p.version}…`,
    'boot.restart': 'Le launcher va redémarrer tout seul.',
    'boot.opening': 'Ouverture du launcher…',
    'boot.later': 'La mise à jour sera proposée dans le launcher.',
};

const en = {
    'win.min': 'Minimize',
    'win.max': 'Maximize',
    'win.close': 'Close',

    'nav.home': 'Home',
    'nav.news': 'News',
    'nav.mods': 'Mods',
    'nav.settings': 'Settings',
    'nav.account': 'Account',

    'splash.1': 'Waking up the moon…',
    'splash.2': 'Reading the starry sky…',
    'splash.3': 'Reaching the server…',
    'splash.4': 'Aligning the stars…',
    'splash.5': 'Getting the launcher ready…',
    'splash.offline': 'Offline mode',
    'splash.ready': 'Good night on LunarCraft ✦',
    'common.retry': 'Try again',

    'login.title': 'Welcome to <em>LunarCraft</em>',
    'login.lead': 'Sign in with the Microsoft account that owns Minecraft.',
    'login.leadAdd': 'Add another Microsoft account that owns Minecraft.',
    'login.button': 'Sign in with Microsoft',
    'login.opening': 'Microsoft window open…',
    'login.blankRetry': 'The Microsoft page stayed blank, trying again…',
    'login.webview': 'Reinstall WebView2',
    'login.logs': 'Logs',
    'login.note': 'Your password is entered on Microsoft\'s site, never in the launcher.',
    'login.back': 'Back',
    'login.welcome': n => `Welcome, ${n.name}!`,
    'step.msToken': 'Signing in to Microsoft',
    'step.xbl': 'Signing in to Xbox Live',
    'step.xsts': 'Xbox authorization',
    'step.mcToken': 'Signing in to Minecraft',
    'step.mcProfile': 'Fetching your profile',
    'step.retry': p => `retrying (${p.attempt}/3)`,
    'step.retryShort': ' (retrying)',

    'acc.microsoft': 'Microsoft account',
    'acc.selected': p => `Switched to ${p.name}`,
    'acc.playing': 'Playing',
    'acc.add': 'Add an account',
    'acc.manage': 'Manage accounts',
    'acc.expiredTitle': 'Session expired',
    'acc.expiredOf': p => `${p.name}'s session has expired`,
    'acc.expiredYour': 'Your session has expired',
    'acc.expiredBody': p => `${p.who}. Sign in again to keep playing.`,
    'acc.later': 'Later',
    'acc.relogin': 'Sign in again',

    'home.kicker': p => `Modded server · Minecraft ${p.version}`,
    'home.play': 'Play',
    'home.playing': 'Playing',
    'home.options': 'Game options',
    'home.loader': p => `Forge ${p.version}`,
    'home.mods': p => `${p.n} mods`,
    'home.statusConnecting': 'Reaching the server…',
    'home.statusOnline': p => `Online · ${p.n} / ${p.max} ${pluralEn(p.n, 'player', 'players')}`,
    'home.statusOffline': 'Server offline',
    'home.statusUnknown': 'Status unknown',
    'home.allNews': 'All news',
    'w.news': 'News',
    'w.seeAll': 'See all',
    'w.online': 'Online',
    'w.offline': 'Offline',
    'w.connecting': 'Connecting…',
    'w.unknown': 'Status unknown',
    'w.of': p => `of ${p.max} ${pluralEn(p.max, 'player', 'players')}`,
    'w.players': p => `${pluralEn(p.n, 'player online', 'players online')}`,
    'home.noNewsCard': 'No news yet',

    'play.ready': 'Ready to play',
    'play.readySub': 'The moon is waiting for you.',
    'play.firstLaunch': 'First launch: the game will be downloaded (about 1 GB).',
    'play.others': p => `${p.n} ${pluralEn(p.n, 'game', 'games')} running with another account.`,
    'play.ingame': 'Playing',
    'play.ingameSub': p => `${p.name} is playing on LunarCraft ✦ Pick another account to start another game.`,
    'play.thisAccount': 'This account',
    'play.preparing': 'Getting ready',
    'play.starting': 'Minecraft is starting',
    'play.startingSub': 'The game window will open in a moment…',
    'play.cancel': 'Cancel',
    'play.cancelling': 'Cancelling…',
    'play.cancelled': 'Launch cancelled',
    'play.log': 'Game log',
    'play.eta': p => `${p.t} left`,
    'play.javaSettings': 'Java settings',
    'play.close': 'Close',
    'play.ok': 'Got it',


    'crash.title': 'The game stopped',
    'crash.titleOf': p => `${p.name}'s game stopped`,
    'crash.body': p => `Minecraft stopped unexpectedly${p.code != null ? ` (code ${p.code})` : ''}.`,
    'crash.quick': 'It closed shortly after starting, so some client files may be damaged. A clean reinstall fixes most of these problems.',
    'crash.later': 'If it keeps happening, a clean reinstall may help. The crash report has the details.',
    'crash.report': 'View report',
    'crash.copy': 'Copy log',
    'crash.copied': 'Log copied',
    'log.title': 'Game log',
    'log.titleOf': p => `Game log · ${p.name}`,
    'log.folder': 'Logs folder',

    'news.title': 'News',
    'news.lead': 'The latest announcements from the LunarCraft team.',
    'news.refresh': 'Refresh',
    'news.new': 'NEW',
    'news.empty': 'No news for now.',
    'news.error': 'Couldn\'t load the news.',
    'news.open': 'Open in browser',
    'news.read': 'Read',

    'mods.title': 'Mods',
    'mods.lead': p => `${p.n} mods are installed automatically. Mods that aren't part of the server are removed from the mods folder at every launch.`,
    'mods.optional': 'Optional mods',
    'mods.none': 'This server has no optional mods.',
    'mods.openFolder': 'Open mods folder',

    'upd.pill': p => `Update ${p.version}`,
    'upd.pillShort': 'Update',
    'upd.install': 'Install the update',
    'upd.upToDate': 'The launcher is up to date',
    'upd.defaultNotes': 'Improvements and fixes.',
    'upd.body': p => `A new version of the launcher is available${p.size ? ` (${p.size})` : ''}. It installs in a few seconds, then the launcher restarts by itself.`,
    'upd.later': 'Later',
    'upd.now': 'Install now',
    'upd.waitGame': 'Wait until your game is over to update',
    'upd.downloading': 'Downloading…',
    'upd.downloadingPct': p => `Downloading ${p.pct}%`,

    're.title': 'Reinstall the client?',
    're.body': p => `The client files will be deleted, then downloaded again at the next launch:\n${p.dir}\n\nYour screenshots and game settings (controls, graphics) will be lost. Your accounts and launcher settings are kept.`,
    're.cancel': 'Cancel',
    're.confirm': 'Delete and reinstall',
    're.deleting': 'Deleting…',
    're.doneTitle': 'Client deleted',
    're.doneBody': 'The client files were deleted. Launch the game to download everything again (it can take a few minutes).',
    're.launch': 'Launch the game',
    're.button': 'Clean reinstall',

    'set.title': 'Settings',
    'set.version': p => `Version ${p.v}`,
    'tab.account': 'Accounts',
    'tab.game': 'Game',
    'tab.java': 'Memory & Java',
    'tab.mods': 'Mods',
    'tab.launcher': 'Launcher',
    'tab.about': 'About',
    'tab.access': 'Accessibility',
    'set.a.lead': 'Make the launcher easier to read and use.',
    'set.a.size': 'Text and interface size',
    'set.a.sizeDesc': 'Enlarges the whole launcher. Adds up to the text size set in Windows.',
    'set.a.keys': 'Shortcuts: Ctrl + to enlarge, Ctrl − to shrink, Ctrl 0 to go back to 100%.',
    'set.a.sizeToast': p => `Interface size: ${p.v}%`,
    'set.a.hc': 'More readable interface',
    'set.a.hcDesc': 'Solid backgrounds and stronger contrast instead of transparent glass effects.',

    'set.acc.lead': 'The selected account is used to play. You can add several.',
    'set.acc.selected': 'Selected',
    'set.acc.use': 'Use',
    'set.acc.logout': 'Sign out',
    'set.acc.logoutTitle': p => `Sign out ${p.name}?`,
    'set.acc.logoutBody': 'The account will be removed from the launcher. You can add it back at any time.',
    'set.acc.logoutBtn': 'Sign out',

    'set.game.lead': 'How Minecraft looks and behaves.',
    'set.game.size': 'Window size',
    'set.game.sizeDesc': 'Used when fullscreen is off.',
    'set.game.fullscreen': 'Fullscreen',
    'set.game.fullscreenDesc': 'Start Minecraft in fullscreen.',
    'set.game.autoConnect': 'Auto-connect',
    'set.game.autoConnectDesc': 'Join the server straight away at launch (if the server allows it).',
    'set.game.hide': 'Minimize the launcher while playing',
    'set.game.hideDesc': 'The launcher tucks itself away when the game window opens, and comes back when you quit.',
    'set.game.folders': 'Game folders',
    'set.game.openFolder': 'Open a folder',
    'set.game.openFolderDesc': 'Screenshots, logs, crash reports…',
    'set.game.screenshots': 'Screenshots',
    'set.game.logs': 'Logs',
    'set.game.game': 'Game',

    'set.java.lead': p => `Your computer has ${p.gb} GB of memory.`,
    'set.java.max': 'Maximum memory',
    'set.java.min': 'Startup memory',
    'set.java.reco': '▲ recommended',
    'set.java.java': 'Java',
    'set.java.bundled': 'Java provided by the launcher (recommended)',
    'set.java.bundledDesc': 'The right Java version is downloaded and used automatically.',
    'set.java.custom': 'Custom Java',
    'set.java.customDesc': 'For advanced users. Minecraft 1.20.1 needs Java 17.',
    'set.java.path': 'Path to javaw.exe',
    'set.java.browse': 'Browse',
    'set.java.pick': 'Choose Java',
    'set.java.args': 'Java arguments',
    'set.java.argsPh': 'Leave empty for the launcher\'s optimized settings',
    'set.java.argsDesc': 'One argument per line. Only change this if you know what you\'re doing.',

    'set.l.lead': 'Language, file location and troubleshooting.',
    'set.l.language': 'Language',
    'set.l.languageDesc': 'Language of the launcher interface.',
    'set.l.langSystem': p => `System language (${p.lang})`,
    'set.l.langFr': 'Français',
    'set.l.langEn': 'English',
    'set.l.dir': 'Game folder',
    'set.l.dirDesc': 'All Minecraft, Java and mod files are stored here.',
    'set.l.change': 'Change',
    'set.l.pickDir': 'Choose the game folder',
    'set.l.dirChanged': 'Game folder changed',
    'set.l.default': 'Default',
    'set.l.open': 'Open',
    'set.l.calm': 'Reduced animations',
    'set.l.calmDesc': 'Fewer animations, for modest computers.',
    'set.l.beta': 'Launcher beta versions',
    'set.l.betaDesc': 'Get test updates before everyone else.',
    'set.l.trouble': 'Troubleshooting',
    'set.l.verify': 'Full check',
    'set.l.verifyDesc': 'At the next launch, every file is read again and compared with the server (slower).',
    'set.l.schedule': 'Schedule',
    'set.l.scheduled': 'The next launch will check every file',
    'set.l.reinstall': 'Clean reinstall',
    'set.l.reinstallDesc': 'Fully deletes the client files to download everything again. Use it if the game crashes for no reason. Your accounts are kept.',
    'set.l.reinstallBtn': 'Reinstall the client',
    'set.l.logs': 'Launcher logs',
    'set.l.logsDesc': 'Useful if you need to report a problem.',

    'set.about.engine': p => `Version ${p.v} · Rust engine`,
    'set.about.available': p => `Version ${p.v} available`,
    'set.about.updates': 'Updates',
    'set.about.availableDesc': 'Install it in one click, the launcher restarts by itself.',
    'set.about.autoDesc': 'The launcher updates itself automatically.',
    'set.about.install': 'Install',
    'set.about.check': 'Check',
    'set.about.checking': 'Checking…',
    'set.about.legal': 'LunarCraft © 2023-2026 FoudreTeam, Foudremagic. Minecraft is a trademark of Mojang AB; this launcher is not affiliated with Mojang or Microsoft.',

    'err.title': 'Error',

    'unit.mb': 'MB',
    'unit.gb': 'GB',
    'unit.s': 's',
    'unit.min': 'min',
    'unit.h': 'h',

    'boot.title': 'LunarCraft',
    'boot.starting': 'Starting…',
    'boot.checking': 'Checking for updates…',
    'boot.downloading': p => `Update ${p.version}: downloading…`,
    'boot.installing': p => `Installing version ${p.version}…`,
    'boot.restart': 'The launcher will restart by itself.',
    'boot.opening': 'Opening the launcher…',
    'boot.later': 'The update will be offered in the launcher.',
};

const DICTS = { fr, en };
let current = 'fr';

/** Langue effective à partir du réglage (« system », « fr », « en ») et de la langue du système. */
export function resolveLang(setting, systemLocale) {
    if (setting === 'fr' || setting === 'en') return setting;
    const loc = String(systemLocale || navigator.language || '').toLowerCase();
    return loc === 'fr' || loc.startsWith('fr-') || loc.startsWith('fr_') ? 'fr' : 'en';
}

export function setLang(lang) {
    current = DICTS[lang] ? lang : 'en';
    document.documentElement.lang = current;
}

export const lang = () => current;
/** Code de locale pour les nombres et les dates. */
export const locale = () => (current === 'fr' ? 'fr-FR' : 'en-GB');

export function t(key, params = {}) {
    const v = DICTS[current][key] ?? DICTS.fr[key];
    if (v == null) return key;
    return typeof v === 'function' ? v(params) : v;
}

/** Traduit les éléments marqués data-i18n (texte), data-i18n-html, data-i18n-title, data-i18n-aria, data-i18n-ph. */
export function applyI18n(root = document) {
    for (const e of root.querySelectorAll('[data-i18n]')) e.textContent = t(e.dataset.i18n);
    for (const e of root.querySelectorAll('[data-i18n-html]')) e.innerHTML = t(e.dataset.i18nHtml);
    for (const e of root.querySelectorAll('[data-i18n-title]')) e.title = t(e.dataset.i18nTitle);
    for (const e of root.querySelectorAll('[data-i18n-aria]')) e.setAttribute('aria-label', t(e.dataset.i18nAria));
    for (const e of root.querySelectorAll('[data-i18n-ph]')) e.placeholder = t(e.dataset.i18nPh);
}

/** Nom d'une locale système dans la langue courante (ex. « fr-FR » → « français »). */
export function localeName(loc) {
    try {
        const code = String(loc || '').replace('_', '-');
        const name = new Intl.DisplayNames([locale()], { type: 'language' }).of(code);
        return name ? name.charAt(0).toUpperCase() + name.slice(1) : code;
    } catch {
        return loc || '?';
    }
}
