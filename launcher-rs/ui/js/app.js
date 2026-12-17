// Interface du LunarCraft Launcher.

import { invoke, listen, appWindow, pick, asError } from './api.js';
import { startSky } from './sky.js';
import { Moon } from './moon.js';

const T = window.__TAURI__;

const $ = id => document.getElementById(id);
const sleep = ms => new Promise(r => setTimeout(r, ms));

const state = {
    info: null,
    settings: null,
    accounts: { accounts: [], selected: null },
    server: null,
    status: null,
    news: [],
    launching: false,
    running: new Set(),
    update: null,
    gameLog: [],
};

let sky = null;
let moon = null;

// ---------------------------------------------------------------- Outils

function esc(s) {
    return String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}

function el(tag, attrs = {}, ...children) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
        if (v == null || v === false) continue;
        if (k === 'class') e.className = v;
        else if (k === 'html') e.innerHTML = v;
        else if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
        else e.setAttribute(k, v === true ? '' : v);
    }
    for (const c of children.flat()) {
        if (c == null || c === false) continue;
        e.append(c instanceof Node ? c : document.createTextNode(String(c)));
    }
    return e;
}

function icon(name, cls = '') {
    const ns = 'http://www.w3.org/2000/svg';
    const svg = document.createElementNS(ns, 'svg');
    if (cls) svg.setAttribute('class', cls);
    const use = document.createElementNS(ns, 'use');
    use.setAttribute('href', `#i-${name}`);
    svg.appendChild(use);
    return svg;
}

function fmtBytes(n) {
    if (!n) return '0 Mo';
    const mb = n / 1048576;
    if (mb >= 1024) return `${(mb / 1024).toLocaleString('fr-FR', { maximumFractionDigits: 2 })} Go`;
    return `${mb.toLocaleString('fr-FR', { maximumFractionDigits: mb < 10 ? 1 : 0 })} Mo`;
}

function fmtDuration(s) {
    if (!isFinite(s) || s <= 0) return '';
    if (s < 60) return `${Math.ceil(s)} s`;
    const m = Math.floor(s / 60);
    return m < 60 ? `${m} min ${Math.round(s % 60).toString().padStart(2, '0')}` : `${Math.floor(m / 60)} h ${m % 60} min`;
}

function fmtDate(iso) {
    if (!iso) return '';
    const d = new Date(iso);
    if (isNaN(d)) return '';
    return d.toLocaleDateString('fr-FR', { day: 'numeric', month: 'long', year: 'numeric' });
}

function avatarUrl(uuid, size = 64) {
    return `https://mc-heads.net/avatar/${encodeURIComponent(uuid)}/${size}`;
}

function setAvatar(img, uuid, name, size) {
    img.onerror = () => {
        img.onerror = null;
        // Repli : initiale dans un carré si le service d'avatars ne répond pas.
        const c = document.createElement('canvas');
        c.width = c.height = 64;
        const g = c.getContext('2d');
        g.fillStyle = '#2b2466'; g.fillRect(0, 0, 64, 64);
        g.fillStyle = '#f6d47a'; g.font = '700 34px Fredoka'; g.textAlign = 'center'; g.textBaseline = 'middle';
        g.fillText((name || '?').charAt(0).toUpperCase(), 32, 35);
        img.src = c.toDataURL();
    };
    img.src = avatarUrl(uuid, size);
}

// ---------------------------------------------------------------- Notifications et fenêtres

function toast(message, kind = 'ok', ms = 3200) {
    const ic = kind === 'err' ? 'warn' : kind === 'info' ? 'info' : 'check';
    const t = el('div', { class: `toast ${kind}` }, icon(ic), message);
    $('toasts').appendChild(t);
    setTimeout(() => { t.classList.add('out'); setTimeout(() => t.remove(), 320); }, ms);
}

/**
 * Fenêtre modale. `actions` : [{ label, kind: 'gold'|'ghost'|'danger'|'link', onClick, left }].
 * `onClick` peut renvoyer false pour garder la fenêtre ouverte.
 */
function modal({ title, body = '', icon: ic = 'info', tone = 'info', actions = [{ label: 'OK', kind: 'gold' }], wide = false, extra = null, dismissable = true }) {
    const wrap = el('div', { class: 'modal-wrap' });
    const box = el('div', { class: `modal glass${wide ? ' wide' : ''}`, role: 'dialog' });
    const close = () => new Promise(res => {
        wrap.classList.add('closing');
        setTimeout(() => { wrap.remove(); res(); }, 250);
        document.removeEventListener('keydown', onKey);
    });
    const onKey = e => { if (e.key === 'Escape' && dismissable) close(); };
    if (ic) box.append(el('div', { class: `m-icon ${tone}` }, icon(ic)));
    box.append(el('h2', {}, title));
    const bodyEl = el('div', { class: 'm-body' });
    if (body instanceof Node) bodyEl.append(body); else bodyEl.textContent = body;
    box.append(bodyEl);
    if (extra) box.append(extra);
    const bar = el('div', { class: 'm-actions' });
    for (const a of actions) {
        const b = el('button', { class: `btn btn-${a.kind || 'ghost'}${a.left ? ' left' : ''}` }, a.label);
        b.addEventListener('click', async () => {
            const keep = a.onClick ? await a.onClick(b) : undefined;
            if (keep !== false) close();
        });
        bar.append(b);
    }
    box.append(bar);
    wrap.append(box);
    if (dismissable) wrap.addEventListener('mousedown', e => { if (e.target === wrap) close(); });
    document.addEventListener('keydown', onKey);
    $('modal-root').append(wrap);
    setTimeout(() => bar.querySelector('.btn-gold')?.focus(), 60);
    return { close, box, body: bodyEl };
}

function showError(err, actions) {
    const e = asError(err);
    return modal({ title: e.title, body: e.message, icon: 'warn', tone: 'danger', actions: actions || [{ label: 'Compris', kind: 'gold' }] });
}

// ---------------------------------------------------------------- Fenêtre

function bindWindow() {
    const w = appWindow();
    $('winMin').addEventListener('click', () => w.minimize());
    $('winMax').addEventListener('click', () => w.toggleMaximize());
    $('winClose').addEventListener('click', () => w.close());
    $('titlebar').addEventListener('dblclick', e => {
        if (e.target.closest('button')) return;
        w.toggleMaximize();
    });
    // Liens externes : toujours dans le navigateur.
    document.addEventListener('click', e => {
        const a = e.target.closest('a[href]');
        if (!a) return;
        e.preventDefault();
        const href = a.getAttribute('href');
        if (/^https?:\/\//i.test(href)) invoke('open_url', { url: href }).catch(showError);
    });
    document.addEventListener('contextmenu', e => {
        if (!e.target.closest('input, textarea, .logbox, .m-body')) e.preventDefault();
    });
}

// ---------------------------------------------------------------- Vues

let currentView = null;

function showView(name) {
    for (const v of document.querySelectorAll('.view')) {
        const on = v.id === `view-${name}`;
        v.classList.toggle('active', on);
        v.classList.remove('entering');
        if (on) { void v.offsetWidth; v.classList.add('entering'); }
    }
    currentView = name;
}

// ---------------------------------------------------------------- Écran de chargement

const SPLASH_MESSAGES = ['Réveil de la lune…', 'Lecture du ciel étoilé…', 'Contact avec le serveur…', 'Alignement des étoiles…', 'Préparation du launcher…'];

function splashTitle() {
    const t = $('splashTitle');
    [...'LunarCraft'].forEach((ch, i) => {
        t.append(el('span', { style: `animation-delay:${1.75 + i * 0.06}s` }, ch));
    });
}

function splashStatus(text) {
    const s = $('splashStatus');
    s.replaceChildren(el('span', {}, text));
}

// Textes agrandis (Windows > Accessibilité > Taille du texte) : la WebView agrandit tout son
// contenu, la place disponible rétrécit d'autant. On agrandit la fenêtre du même facteur (dans
// la limite de l'écran) ; la mise en page souple du CSS s'occupe du reste.
async function fitWindowToTextScale() {
    try {
        const win = appWindow();
        const [phys, dpi] = await Promise.all([win.innerSize(), win.scaleFactor()]);
        const zoom = phys.width / dpi / window.innerWidth;
        if (!(zoom > 1.05)) return;
        let w = 1200 * zoom, h = 730 * zoom;
        const mon = await T.window.currentMonitor();
        if (mon) {
            const s = mon.scaleFactor || dpi;
            w = Math.min(w, mon.size.width / s * 0.94);
            h = Math.min(h, mon.size.height / s * 0.9);
        }
        // La taille minimale (900×580) ne doit pas rendre la fenêtre plus grande que l'écran.
        await win.setMinSize(new T.dpi.LogicalSize(Math.round(Math.min(900, w)), Math.round(Math.min(580, h))));
        await win.setSize(new T.dpi.LogicalSize(Math.round(w), Math.round(h)));
        await win.center();
    } catch (e) {
        console.warn('fitWindowToTextScale', e);
    }
}

async function boot() {
    splashTitle();
    bindWindow();
    sky = startSky();
    moon = new Moon();
    fitWindowToTextScale().finally(() => requestAnimationFrame(() => requestAnimationFrame(() => invoke('window_ready'))));

    let msg = 0;
    const ticker = setInterval(() => splashStatus(SPLASH_MESSAGES[++msg % SPLASH_MESSAGES.length]), 1300);
    const minDelay = sleep(3000);

    try {
        const [info, settings, accounts] = await Promise.all([invoke('app_info'), invoke('get_settings'), invoke('get_accounts')]);
        state.info = info; state.settings = settings; state.accounts = accounts;
        document.body.classList.toggle('mac', info.os === 'osx');
        applyCalm();
        for (const uuid of await invoke('running_games')) state.running.add(uuid);
        const server = await invoke('server_info', { refresh: true });
        state.server = server;
    } catch (e) {
        clearInterval(ticker);
        await minDelay;
        return splashFail(e);
    }
    checkUpdate(false);
    await minDelay;
    clearInterval(ticker);
    splashStatus(state.server.offline ? 'Mode hors ligne' : 'Bonne nuit sur LunarCraft ✦');
    await sleep(500);
    enterApp();
}

function splashFail(e) {
    const err = asError(e);
    const box = $('splashError');
    box.classList.remove('hidden');
    $('splashStatus').classList.add('hidden');
    document.querySelector('.splash-bar').classList.add('hidden');
    box.replaceChildren(
        el('p', {}, el('b', {}, err.title), '\n', err.message),
        el('button', { class: 'btn btn-gold', onclick: () => location.reload() }, icon('refresh'), 'Réessayer'),
    );
}

function enterApp() {
    setPlayUi('idle');
    $('splash').classList.add('leaving');
    setTimeout(() => $('splash').remove(), 1200);
    renderServer();
    if (state.accounts.accounts.length === 0) {
        showView('login');
    } else {
        renderAccount();
        showView('home');
        refreshHomeData();
        validateInBackground();
    }
    setInterval(refreshStatus, 60000);
}

function applyCalm() {
    const calm = !!state.settings?.launcher?.reducedMotion;
    document.body.classList.toggle('calm', calm);
    sky?.setCalm(calm);
}

// ---------------------------------------------------------------- Comptes

function selectedAccount() {
    return state.accounts.accounts.find(a => a.uuid === state.accounts.selected) || null;
}

function renderAccount() {
    const a = selectedAccount();
    $('accName').textContent = a ? a.name : '—';
    if (a) setAvatar($('accAvatar'), a.uuid, a.name, 64);
    if (moon) refreshPlayUi();
}

async function reloadAccounts() {
    state.accounts = await invoke('get_accounts');
    renderAccount();
}

function toggleAccountMenu(force) {
    const menu = $('accountMenu');
    const open = force ?? menu.classList.contains('hidden');
    $('accountChip').classList.toggle('open', open);
    if (!open) { menu.classList.add('hidden'); return; }
    menu.replaceChildren();
    for (const a of state.accounts.accounts) {
        const img = el('img', { class: 'avatar', alt: '' });
        setAvatar(img, a.uuid, a.name, 48);
        menu.append(el('button', {
            class: 'item', onclick: async () => {
                toggleAccountMenu(false);
                if (a.uuid === state.accounts.selected) return;
                await invoke('select_account', { uuid: a.uuid });
                await reloadAccounts();
                toast(`Compte ${a.name} sélectionné`);
            },
        }, img, a.name, state.running.has(a.uuid) ? el('span', { class: 'badge playing' }, 'En jeu') : null,
            a.uuid === state.accounts.selected ? icon('check', 'check') : null));
    }
    menu.append(el('hr'));
    menu.append(el('button', { class: 'item', onclick: () => { toggleAccountMenu(false); openLogin(true); } }, icon('plus', 'ic'), 'Ajouter un compte'));
    menu.append(el('button', { class: 'item', onclick: () => { toggleAccountMenu(false); openSettings('account'); } }, icon('users', 'ic'), 'Gérer les comptes'));
    menu.classList.remove('hidden');
}

async function logout(uuid) {
    await invoke('remove_account', { uuid });
    await reloadAccounts();
    if (state.accounts.accounts.length === 0) {
        closeSettings();
        showView('login');
    }
}

/** Vérifie le compte au démarrage : si la session a expiré, on le dit tout de suite. */
async function validateInBackground() {
    try {
        await invoke('validate_account');
    } catch (e) {
        const err = asError(e);
        if (err.code === 'auth-expired' || err.code === 'auth-invalid') promptRelogin(err);
    }
}

function promptRelogin(err, after) {
    const a = selectedAccount();
    modal({
        title: 'Session expirée',
        body: `${a ? `La session de ${a.name} a expiré` : 'Votre session a expiré'}. Reconnectez-vous pour continuer à jouer.\n\n${err?.message || ''}`,
        icon: 'lock', tone: 'warn',
        actions: [
            { label: 'Plus tard', kind: 'link' },
            { label: 'Se reconnecter', kind: 'gold', onClick: async () => { const ok = await doLogin(); if (ok && after) after(); } },
        ],
    });
}

// ---------------------------------------------------------------- Connexion

const STEP_LABELS = {
    msToken: 'Connexion à Microsoft',
    xbl: 'Connexion à Xbox Live',
    xsts: 'Autorisation Xbox',
    mcToken: 'Connexion à Minecraft',
    mcProfile: 'Récupération du profil',
};

function resetSteps() {
    const list = $('loginSteps');
    list.replaceChildren(...Object.entries(STEP_LABELS).map(([k, label], i) =>
        el('li', { 'data-step': k, style: `animation-delay:${i * 0.06}s` }, el('span', { class: 'dot' }), label, el('small'))));
}

function onAuthStep(e) {
    const li = document.querySelector(`#loginSteps li[data-step="${e.step}"]`);
    if (li) {
        li.className = e.state;
        li.querySelector('small').textContent = e.state === 'retry' ? `nouvel essai (${e.attempt}/3)` : '';
    }
    if (state.launching && STEP_LABELS[e.step] && e.state !== 'done') {
        $('phaseSub').textContent = `${STEP_LABELS[e.step]}${e.state === 'retry' ? ' (nouvel essai)' : ''}…`;
    }
}

function openLogin(adding) {
    $('loginBack').classList.toggle('hidden', !adding);
    $('loginLead').textContent = adding
        ? 'Ajoutez un autre compte Microsoft qui possède Minecraft.'
        : 'Connectez-vous avec le compte Microsoft qui possède Minecraft.';
    $('loginSteps').classList.add('hidden');
    $('loginBtn').classList.remove('hidden');
    closeSettings();
    showView('login');
}

let loginBusy = false;

async function doLogin() {
    if (loginBusy) return false;
    loginBusy = true;
    const btn = $('loginBtn');
    const label = btn.lastChild;
    const old = label.textContent;
    btn.disabled = true;
    label.textContent = ' Fenêtre Microsoft ouverte…';
    resetSteps();
    try {
        const acc = await invoke('login');
        await reloadAccounts();
        toast(`Bienvenue, ${acc.name} !`);
        await sleep(450);
        if (currentView === 'login') {
            showView('home');
            refreshHomeData();
        }
        return true;
    } catch (e) {
        const err = asError(e);
        if (err.code !== 'login-cancelled' && err.code !== 'login-open') {
            showError(err, [
                { label: 'Fermer', kind: 'link' },
                { label: 'Réessayer', kind: 'gold', onClick: () => { setTimeout(doLogin, 50); } },
            ]);
        }
        return false;
    } finally {
        loginBusy = false;
        btn.disabled = false;
        label.textContent = old;
        setTimeout(() => $('loginSteps').classList.add('hidden'), 1200);
    }
}

// ---------------------------------------------------------------- Accueil

function renderServer() {
    const s = state.server;
    if (!s) return;
    $('homeTitle').textContent = s.name || 'LunarCraft';
    $('homeDesc').textContent = s.description || '';
    $('homeEyebrow').textContent = `Serveur moddé · Minecraft ${s.minecraftVersion}`;
    $('versionText').textContent = `Forge ${s.minecraftVersion}`;
    $('modsText').textContent = `${s.modCount} mods`;
}

async function refreshStatus() {
    try {
        const st = await invoke('server_status');
        state.status = st;
        $('statusDot').className = `live ${st.online ? 'on' : 'off'}`;
        $('statusText').textContent = st.online
            ? `En ligne · ${st.players} / ${st.maxPlayers} joueur${st.players > 1 ? 's' : ''}`
            : 'Serveur hors ligne';
        $('pingChip').classList.toggle('hidden', !st.online);
        $('pingText').textContent = `${st.pingMs} ms`;
    } catch {
        $('statusDot').className = 'live off';
        $('statusText').textContent = 'État inconnu';
    }
}

async function refreshNews() {
    const list = $('newsList');
    try {
        const items = await invoke('get_news');
        state.news = items;
        let seen = '';
        try { seen = localStorage.getItem('lc-news-seen') || ''; } catch { /* stockage indisponible */ }
        list.replaceChildren();
        if (items.length === 0) {
            list.append(el('div', { class: 'news-empty glass' }, 'Aucune annonce pour le moment.'));
            return;
        }
        items.slice(0, 20).forEach((n, i) => {
            const isNew = seen && n.date && n.date > seen;
            const card = el('button', { class: 'news-card glass', style: `animation: fadeUp .7s var(--ease-out) ${0.05 * i}s both` },
                el('div', { class: 'meta' }, isNew ? el('span', { class: 'new' }, 'NOUVEAU') : null, el('span', {}, fmtDate(n.date)), n.author ? el('span', {}, `· ${n.author}`) : null),
                el('h3', {}, n.title),
                el('p', {}, textOf(n.content)));
            card.addEventListener('click', () => openArticle(n));
            list.append(card);
        });
        try { if (items[0]?.date) localStorage.setItem('lc-news-seen', items[0].date); } catch { /* ignoré */ }
    } catch {
        list.replaceChildren(el('div', { class: 'news-empty glass' }, 'Impossible de charger les annonces.'));
    }
}

function textOf(html) {
    const d = document.createElement('div');
    d.innerHTML = window.DOMPurify.sanitize(html || '', { ALLOWED_TAGS: ['p', 'br', 'b', 'i', 'em', 'strong'] });
    return d.textContent.trim().replace(/\s+/g, ' ');
}

function openArticle(n) {
    const clean = window.DOMPurify.sanitize(n.content || '', {
        FORBID_TAGS: ['style', 'form', 'input', 'button', 'iframe', 'object', 'embed'],
        FORBID_ATTR: ['style'],
    });
    const body = el('div', { class: 'article' });
    body.innerHTML = clean;
    body.prepend(el('div', { class: 'article-meta' }, [fmtDate(n.date), n.author].filter(Boolean).join(' · ')));
    const actions = [{ label: 'Fermer', kind: 'gold' }];
    if (n.link) actions.unshift({ label: 'Ouvrir dans le navigateur', kind: 'ghost', left: true, onClick: () => { invoke('open_url', { url: n.link }); return false; } });
    modal({ title: n.title, body, icon: 'news', tone: 'info', wide: true, actions });
}

function refreshHomeData() {
    refreshStatus();
    refreshNews();
}

// ---------------------------------------------------------------- Lancement

function setPlayUi(mode) {
    const btn = $('playBtn');
    btn.classList.remove('idle', 'busy', 'ingame');
    btn.classList.add(mode);
    $('cancelBtn').classList.toggle('hidden', mode !== 'busy');
    $('logBtn').classList.toggle('hidden', mode !== 'ingame');
    $('progress').classList.toggle('on', mode === 'busy');
    if (mode === 'idle') {
        const others = state.running.size;
        $('phaseTitle').textContent = 'Prêt à jouer';
        $('phaseSub').textContent = others > 0
            ? `${others} partie${others > 1 ? 's' : ''} en cours avec un autre compte.`
            : state.info?.launchedOnce ? 'La lune vous attend.' : 'Premier lancement : le jeu sera téléchargé (environ 1 Go).';
        moon.set(1);
        btn.setAttribute('aria-label', 'Jouer');
    } else if (mode === 'ingame') {
        moon.set(1);
        const a = selectedAccount();
        $('phaseTitle').textContent = 'En jeu';
        $('phaseSub').textContent = `${a ? a.name : 'Ce compte'} joue sur LunarCraft ✦ Choisissez un autre compte pour lancer une autre partie.`;
        btn.setAttribute('aria-label', 'Journal du jeu');
    }
}

/** Met le bouton Jouer dans l'état du compte sélectionné. */
function refreshPlayUi() {
    if (state.launching) return;
    setPlayUi(state.running.has(state.accounts.selected) ? 'ingame' : 'idle');
}

function onLaunchProgress(p) {
    if (!state.launching) return;
    $('phaseTitle').textContent = p.label;
    let sub = p.detail || '';
    if (p.download) {
        const d = p.download;
        const eta = d.speed > 0 ? (d.totalBytes - d.doneBytes) / d.speed : 0;
        sub = `${fmtBytes(d.doneBytes)} / ${fmtBytes(d.totalBytes)}`;
        if (d.speed > 0) sub += ` · ${fmtBytes(d.speed)}/s`;
        if (eta > 1) sub += ` · encore ${fmtDuration(eta)}`;
    }
    if (sub || p.phase !== 'account') $('phaseSub').textContent = sub;
    $('progressBar').style.width = `${Math.max(1, p.percent)}%`;
    moon.set(p.percent / 100);
}

async function play() {
    if (state.launching) return;
    if (state.running.has(state.accounts.selected)) return openGameLog(state.accounts.selected);
    const launchedFor = state.accounts.selected;
    state.launching = true;
    state.gameLog = [];
    moon.set(0, true);
    setPlayUi('busy');
    $('phaseTitle').textContent = 'Préparation';
    $('phaseSub').textContent = '';
    $('progressBar').style.width = '1%';
    try {
        await invoke('launch_game');
        state.running.add(launchedFor);
        state.launching = false;
        refreshPlayUi();
        if (state.accounts.selected === launchedFor) {
            $('phaseTitle').textContent = 'Minecraft démarre';
            $('phaseSub').textContent = 'La fenêtre du jeu va s\'ouvrir dans un instant…';
        }
    } catch (e) {
        const err = asError(e);
        state.launching = false;
        refreshPlayUi();
        handleLaunchError(err);
    } finally {
        state.launching = false;
    }
}

function handleLaunchError(err) {
    switch (err.code) {
        case 'cancelled':
            toast('Lancement annulé', 'info');
            return;
        case 'auth-none':
            openLogin(false);
            return;
        case 'auth-expired':
        case 'auth-invalid':
            promptRelogin(err, play);
            return;
        case 'java-missing':
            showError(err, [{ label: 'Fermer', kind: 'link' }, { label: 'Réglages Java', kind: 'gold', onClick: () => openSettings('java') }]);
            return;
        case 'missing-file':
            showError(err);
            return;
        default:
            showError(err, [
                { label: 'Réinstallation propre', kind: 'danger', left: true, onClick: () => { confirmReinstall(); } },
                { label: 'Fermer', kind: 'link' },
                { label: 'Réessayer', kind: 'gold', onClick: () => { setTimeout(play, 50); } },
            ]);
    }
}

function onGameState(s) {
    state.running.add(s.uuid);
    refreshPlayUi();
}

function onGameExit(ex) {
    state.running.delete(ex.uuid);
    refreshPlayUi();
    refreshStatus();
    if (ex.crashed) showCrash(ex);
}

function logBox(lines, tall = false) {
    const box = el('div', { class: `logbox${tall ? ' tall' : ''}` });
    appendLog(box, lines);
    return box;
}

function appendLog(box, lines) {
    const frag = document.createDocumentFragment();
    for (const l of lines) {
        const cls = /\b(ERROR|FATAL|Exception|Caused by)\b/.test(l) ? 'err' : /\bWARN\b/.test(l) ? 'warn' : null;
        frag.append(el('div', { class: cls }, l));
    }
    const atBottom = box.scrollTop + box.clientHeight >= box.scrollHeight - 30;
    box.append(frag);
    while (box.childElementCount > 1500) box.firstChild.remove();
    if (atBottom) box.scrollTop = box.scrollHeight;
}

function showCrash(ex) {
    const quick = ex.durationSecs < 180;
    const body = `Minecraft s'est arrêté de manière inattendue${ex.code != null ? ` (code ${ex.code})` : ''}.\n`
        + (quick
            ? 'Il s\'est fermé peu après son démarrage : des fichiers du client sont peut-être abîmés. Une réinstallation propre règle la plupart de ces problèmes.'
            : 'Si le problème se répète, une réinstallation propre peut aider. Le rapport de plantage contient les détails.');
    const actions = [
        { label: 'Réinstallation propre', kind: 'danger', left: true, onClick: () => { confirmReinstall(); } },
    ];
    if (ex.crashReport) actions.push({ label: 'Voir le rapport', kind: 'ghost', onClick: () => { invoke('open_crash_report', { path: ex.crashReport }).catch(showError); return false; } });
    actions.push({ label: 'Copier le journal', kind: 'ghost', onClick: async () => { await navigator.clipboard.writeText(ex.logTail.join('\n')); toast('Journal copié'); return false; } });
    actions.push({ label: 'Fermer', kind: 'gold' });
    const box = logBox(ex.logTail);
    const multi = state.accounts.accounts.length > 1;
    modal({ title: multi ? `Le jeu de ${ex.name} s'est arrêté` : 'Le jeu s\'est arrêté', body, icon: 'warn', tone: 'danger', wide: true, extra: box, actions });
    setTimeout(() => { box.scrollTop = box.scrollHeight; }, 50);
}

let liveLog = null;
let liveLogUuid = null;

async function openGameLog(uuid = state.accounts.selected) {
    const lines = await invoke('game_log', { uuid });
    const box = logBox(lines, true);
    liveLog = box;
    liveLogUuid = uuid;
    const acc = state.accounts.accounts.find(a => a.uuid === uuid);
    const m = modal({
        title: acc && state.accounts.accounts.length > 1 ? `Journal du jeu · ${acc.name}` : 'Journal du jeu', body: '', icon: 'terminal', tone: 'info', wide: true, extra: box,
        actions: [
            { label: 'Dossier des journaux', kind: 'ghost', left: true, onClick: () => { invoke('open_folder', { kind: 'logs' }); return false; } },
            { label: 'Fermer', kind: 'gold', onClick: () => { liveLog = null; } },
        ],
    });
    m.box.parentElement.addEventListener('animationend', () => { if (!document.body.contains(box)) liveLog = null; });
    setTimeout(() => { box.scrollTop = box.scrollHeight; }, 30);
}

// ---------------------------------------------------------------- Mises à jour du launcher

async function checkUpdate(manual) {
    try {
        const u = await invoke('check_update');
        state.update = u;
        $('updatePill').classList.toggle('hidden', !u);
        if (u) $('updatePill').querySelector('span').textContent = `Mise à jour ${u.version}`;
        if (manual && !u) toast('Le launcher est à jour', 'ok');
        if (manual && u) showUpdate();
        return u;
    } catch (e) {
        if (manual) showError(e);
        return null;
    }
}

function showUpdate() {
    const u = state.update;
    if (!u) return;
    const notes = el('div', { class: 'notes' }, u.notes || 'Améliorations et corrections.');
    modal({
        title: `LunarCraft Launcher ${u.version}`,
        body: `Une nouvelle version du launcher est disponible${u.size ? ` (${fmtBytes(u.size)})` : ''}. Elle s'installe en quelques secondes, puis le launcher redémarre tout seul.`,
        icon: 'download', tone: 'ok', extra: notes,
        actions: [
            { label: 'Plus tard', kind: 'link' },
            { label: 'Installer maintenant', kind: 'gold', onClick: () => { installUpdate(); } },
        ],
    });
}

async function installUpdate() {
    if (state.launching || state.running.size > 0) {
        toast('Attendez la fin de la partie pour mettre à jour', 'info');
        return;
    }
    const pill = $('updatePill');
    pill.disabled = true;
    pill.querySelector('span').textContent = 'Téléchargement…';
    try {
        await invoke('install_update');
    } catch (e) {
        pill.disabled = false;
        pill.querySelector('span').textContent = `Mise à jour ${state.update?.version ?? ''}`;
        showError(e);
    }
}

// ---------------------------------------------------------------- Réinstallation

function confirmReinstall() {
    modal({
        title: 'Réinstaller le client ?',
        body: `Les fichiers du client seront supprimés puis retéléchargés au prochain lancement :\n${state.info?.dataDir || ''}\n\nVos captures d'écran et réglages du jeu (touches, graphismes) seront perdus. Vos comptes et les réglages du launcher sont conservés.`,
        icon: 'warn', tone: 'warn',
        actions: [
            { label: 'Annuler', kind: 'link' },
            {
                label: 'Supprimer et réinstaller', kind: 'danger', onClick: async b => {
                    b.disabled = true; b.textContent = 'Suppression…';
                    try {
                        await invoke('clean_reinstall');
                        closeSettings();
                        modal({
                            title: 'Client supprimé', icon: 'check', tone: 'ok',
                            body: 'Les fichiers du client ont été supprimés. Lancez le jeu pour tout retélécharger (cela peut prendre quelques minutes).',
                            actions: [{ label: 'Plus tard', kind: 'link' }, { label: 'Lancer le jeu', kind: 'gold', onClick: () => { setTimeout(play, 50); } }],
                        });
                    } catch (e) {
                        showError(e);
                    }
                },
            },
        ],
    });
}

// ---------------------------------------------------------------- Réglages

let settingsTab = 'account';
let saveTimer = null;

function openSettings(tab = 'account') {
    const s = $('settings');
    s.classList.remove('closing');
    s.classList.add('open');
    switchTab(tab);
    $('settingsFoot').textContent = `Version ${state.info?.version ?? ''}`;
}

function closeSettings() {
    const s = $('settings');
    if (!s.classList.contains('open')) return;
    s.classList.add('closing');
    setTimeout(() => s.classList.remove('open', 'closing'), 330);
}

function switchTab(tab) {
    settingsTab = tab;
    for (const t of document.querySelectorAll('.tab')) {
        t.classList.toggle('on', t.dataset.tab === tab);
        // Onglets en ligne (fenêtre étroite ou textes agrandis) : l'onglet choisi reste visible.
        if (t.dataset.tab === tab) t.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    }
    const pane = $('settingsPane');
    pane.replaceChildren();
    const section = el('section');
    ({ account: tabAccount, game: tabGame, java: tabJava, mods: tabMods, launcher: tabLauncher, about: tabAbout })[tab](section);
    pane.append(section);
    pane.scrollTop = 0;
}

function saveSettings(immediate = false) {
    clearTimeout(saveTimer);
    const run = async () => {
        try {
            state.settings = await invoke('save_settings', { settings: state.settings });
            applyCalm();
        } catch (e) {
            showError(e);
            state.settings = await invoke('get_settings');
        }
    };
    if (immediate) run(); else saveTimer = setTimeout(run, 350);
}

function switchField(title, desc, checked, onChange) {
    const input = el('input', { type: 'checkbox' });
    input.checked = !!checked;
    input.addEventListener('change', () => onChange(input.checked));
    return el('div', { class: 'field' }, el('div', { class: 'txt' }, el('b', {}, title), desc ? el('span', {}, desc) : null),
        el('label', { class: 'switch' }, input, el('i')));
}

function head(section, title, lead) {
    section.append(el('h3', {}, title));
    if (lead) section.append(el('p', { class: 'lead' }, lead));
}

function tabAccount(sec) {
    head(sec, 'Comptes', 'Le compte sélectionné est utilisé pour jouer. Vous pouvez en ajouter plusieurs.');
    for (const a of state.accounts.accounts) {
        const sel = a.uuid === state.accounts.selected;
        const img = el('img', { class: 'avatar', alt: '' });
        setAvatar(img, a.uuid, a.name, 88);
        sec.append(el('div', { class: `acc-row${sel ? ' sel' : ''}` }, img,
            el('div', { class: 'name' }, el('b', {}, a.name), el('small', {}, a.uuid)),
            sel ? el('span', { class: 'badge' }, 'Sélectionné')
                : el('button', { class: 'btn btn-ghost btn-sm', onclick: async () => { await invoke('select_account', { uuid: a.uuid }); await reloadAccounts(); switchTab('account'); } }, 'Utiliser'),
            el('button', {
                class: 'btn btn-link', title: 'Se déconnecter', onclick: () => modal({
                    title: `Déconnecter ${a.name} ?`, body: 'Le compte sera retiré du launcher. Vous pourrez le rajouter à tout moment.', icon: 'logout', tone: 'warn',
                    actions: [{ label: 'Annuler', kind: 'link' }, { label: 'Déconnecter', kind: 'danger', onClick: async () => { await logout(a.uuid); if (settingsTab === 'account' && $('settings').classList.contains('open')) switchTab('account'); } }],
                }),
            }, icon('logout'))));
    }
    sec.append(el('button', { class: 'btn btn-gold', style: 'margin-top:10px', onclick: () => openLogin(true) }, icon('plus'), 'Ajouter un compte'));
}

function tabGame(sec) {
    const g = state.settings.game;
    head(sec, 'Jeu', 'Affichage et comportement de Minecraft.');
    const w = el('input', { class: 'input num', type: 'number', min: 640, max: 7680, value: g.width });
    const h = el('input', { class: 'input num', type: 'number', min: 480, max: 4320, value: g.height });
    const onRes = () => { g.width = parseInt(w.value) || 1280; g.height = parseInt(h.value) || 720; saveSettings(); };
    w.addEventListener('change', onRes); h.addEventListener('change', onRes);
    const grp = el('div', { class: 'group' },
        el('div', { class: 'field' }, el('div', { class: 'txt' }, el('b', {}, 'Taille de la fenêtre'), el('span', {}, 'Utilisée quand le plein écran est désactivé.')),
            el('div', { class: 'res-row' }, w, '×', h)),
        switchField('Plein écran', 'Démarrer Minecraft en plein écran.', g.fullscreen, v => { g.fullscreen = v; saveSettings(); }),
        switchField('Connexion automatique', 'Rejoindre directement le serveur au lancement (si le serveur l\'autorise).', g.autoConnect, v => { g.autoConnect = v; saveSettings(); }),
        switchField('Réduire le launcher pendant le jeu', 'Le launcher se range quand la fenêtre du jeu s\'ouvre, et revient quand vous quittez.', state.settings.launcher.hideWhilePlaying, v => { state.settings.launcher.hideWhilePlaying = v; saveSettings(); }),
    );
    sec.append(grp);
    sec.append(el('div', { class: 'group-title' }, 'Dossiers du jeu'));
    sec.append(el('div', { class: 'group' }, el('div', { class: 'field' },
        el('div', { class: 'txt' }, el('b', {}, 'Ouvrir un dossier'), el('span', {}, 'Captures d\'écran, journaux, rapports de plantage…')),
        el('div', { class: 'path-row' },
            el('button', { class: 'btn btn-ghost btn-sm', onclick: () => invoke('open_folder', { kind: 'screenshots' }).catch(showError) }, 'Captures'),
            el('button', { class: 'btn btn-ghost btn-sm', onclick: () => invoke('open_folder', { kind: 'logs' }).catch(showError) }, 'Journaux'),
            el('button', { class: 'btn btn-ghost btn-sm', onclick: () => invoke('open_folder', { kind: 'instance' }).catch(showError) }, icon('folder'), 'Jeu')))));
}

function ramSlider(label, value, min, max, reco, onChange) {
    const out = el('b', {}, '');
    const range = el('input', { class: 'range', type: 'range', min, max, step: 256, value });
    const show = () => {
        const v = parseInt(range.value);
        out.textContent = `${(v / 1024).toLocaleString('fr-FR', { maximumFractionDigits: 2 })} Go`;
        range.style.setProperty('--p', `${((v - min) / (max - min)) * 100}%`);
    };
    range.addEventListener('input', show);
    range.addEventListener('change', () => onChange(parseInt(range.value)));
    show();
    const scale = el('div', { class: 'ram-scale' }, el('span', {}, `${(min / 1024).toFixed(0)} Go`), el('span', {}, `${(max / 1024).toFixed(0)} Go`));
    if (reco) {
        const pct = ((reco - min) / (max - min)) * 100;
        scale.append(el('span', { class: 'ram-reco', style: `left:${pct}%` }, '▲ conseillé'));
    }
    return el('div', { class: 'ram' }, el('div', { class: 'ram-top' }, el('span', {}, label), out), range, scale);
}

function tabJava(sec) {
    const j = state.settings.java;
    const info = state.info;
    head(sec, 'Mémoire & Java', `Votre ordinateur a ${(info.totalRamMb / 1024).toLocaleString('fr-FR', { maximumFractionDigits: 1 })} Go de mémoire.`);
    sec.append(el('div', { class: 'group' },
        el('div', { class: 'field col' }, ramSlider('Mémoire maximale', j.maxRamMb, 1024, info.maxRamMb, info.recommendedRamMb, v => {
            j.maxRamMb = v; if (j.minRamMb > v) j.minRamMb = v; saveSettings();
        })),
        el('div', { class: 'field col' }, ramSlider('Mémoire au démarrage', j.minRamMb, 512, Math.max(1024, info.maxRamMb), null, v => {
            j.minRamMb = Math.min(v, j.maxRamMb); saveSettings();
        })),
    ));

    sec.append(el('div', { class: 'group-title' }, 'Java'));
    const custom = !!j.executable;
    const pathInput = el('input', { class: 'input', value: j.executable || '', placeholder: 'Chemin vers javaw.exe', readonly: true });
    const cardLauncher = el('label', { class: `radio-card${custom ? '' : ' on'}` },
        el('input', { type: 'radio', name: 'java', checked: !custom }),
        el('div', {}, el('b', {}, 'Java fourni par le launcher (recommandé)'), el('span', {}, 'La bonne version de Java est téléchargée et utilisée automatiquement.')));
    const cardCustom = el('label', { class: `radio-card${custom ? ' on' : ''}` },
        el('input', { type: 'radio', name: 'java', checked: custom }),
        el('div', { style: 'flex:1' }, el('b', {}, 'Java personnalisé'), el('span', {}, 'Pour les utilisateurs avancés. Minecraft 1.20.1 demande Java 17.'),
            el('div', { class: 'path-row', style: 'margin-top:10px' }, pathInput,
                el('button', {
                    class: 'btn btn-ghost btn-sm', onclick: async e => {
                        e.preventDefault();
                        const p = await pick({ title: 'Choisir Java', filters: [{ name: 'Java', extensions: ['exe', ''] }] });
                        if (p) { j.executable = p; pathInput.value = p; saveSettings(true); switchTab('java'); }
                    },
                }, 'Parcourir'))));
    cardLauncher.querySelector('input').addEventListener('change', () => { j.executable = null; saveSettings(true); switchTab('java'); });
    cardCustom.querySelector('input').addEventListener('change', async () => {
        if (!j.executable) {
            const p = await pick({ title: 'Choisir Java', filters: [{ name: 'Java', extensions: ['exe', ''] }] });
            if (p) { j.executable = p; saveSettings(true); }
        }
        switchTab('java');
    });
    sec.append(cardLauncher, cardCustom);

    sec.append(el('div', { class: 'group-title' }, 'Arguments Java'));
    const ta = el('textarea', { class: 'input', placeholder: 'Laissez vide pour les réglages optimisés du launcher' });
    ta.value = (j.jvmArgs || []).join('\n');
    ta.addEventListener('change', () => { j.jvmArgs = ta.value.split(/\s+/).filter(Boolean); saveSettings(); });
    sec.append(el('div', { class: 'group' }, el('div', { class: 'field col' }, el('div', { class: 'txt' }, el('span', {}, 'Un argument par ligne. À ne modifier que si vous savez ce que vous faites.')), ta)));
}

function tabMods(sec) {
    const s = state.server;
    head(sec, 'Mods', `${s?.modCount ?? 0} mods sont installés automatiquement. Les mods qui ne font pas partie du serveur sont retirés du dossier mods à chaque lancement.`);
    const opts = s?.optionalMods || [];
    if (opts.length === 0) {
        sec.append(el('div', { class: 'group' }, el('div', { class: 'field' }, el('div', { class: 'txt' }, el('span', {}, 'Aucun mod optionnel pour ce serveur.')))));
    } else {
        sec.append(el('div', { class: 'group-title' }, 'Mods optionnels'));
        sec.append(el('div', { class: 'group' }, ...opts.map(m => switchField(m.name, null, m.enabled, async v => {
            m.enabled = v;
            try { await invoke('set_optional_mod', { key: m.key, enabled: v }); } catch (e) { showError(e); }
        }))));
    }
    sec.append(el('button', { class: 'btn btn-ghost', onclick: () => invoke('open_folder', { kind: 'mods' }).catch(showError) }, icon('folder'), 'Ouvrir le dossier mods'));
}

function tabLauncher(sec) {
    const l = state.settings.launcher;
    head(sec, 'Launcher', 'Emplacement des fichiers et dépannage.');
    const dir = el('input', { class: 'input', value: state.info.dataDir, readonly: true });
    sec.append(el('div', { class: 'group' },
        el('div', { class: 'field col' },
            el('div', { class: 'txt' }, el('b', {}, 'Dossier du jeu'), el('span', {}, 'Tous les fichiers de Minecraft, de Java et des mods sont stockés ici.')),
            el('div', { class: 'path-row' }, dir,
                el('button', {
                    class: 'btn btn-ghost btn-sm', onclick: async () => {
                        const p = await pick({ directory: true, title: 'Choisir le dossier du jeu' });
                        if (!p) return;
                        l.dataDirectory = p; saveSettings(true);
                        state.info = await invoke('app_info'); dir.value = state.info.dataDir;
                        toast('Dossier du jeu modifié');
                    },
                }, 'Changer'),
                l.dataDirectory ? el('button', {
                    class: 'btn btn-link', onclick: async () => {
                        l.dataDirectory = null; saveSettings(true);
                        state.info = await invoke('app_info'); switchTab('launcher');
                    },
                }, 'Par défaut') : null,
                el('button', { class: 'btn btn-ghost btn-sm', onclick: () => invoke('open_folder', { kind: 'data' }).catch(showError) }, icon('folder'), 'Ouvrir'))),
        switchField('Animations réduites', 'Moins d\'animations, pour les ordinateurs modestes.', l.reducedMotion, v => { l.reducedMotion = v; saveSettings(); }),
        switchField('Versions bêta du launcher', 'Recevoir les mises à jour de test avant tout le monde.', l.allowPrerelease, v => { l.allowPrerelease = v; saveSettings(); }),
    ));
    sec.append(el('div', { class: 'group-title' }, 'Dépannage'));
    sec.append(el('div', { class: 'group' },
        el('div', { class: 'field' },
            el('div', { class: 'txt' }, el('b', {}, 'Vérification complète'), el('span', {}, 'Au prochain lancement, chaque fichier est relu et comparé au serveur (plus long).')),
            el('button', { class: 'btn btn-ghost btn-sm', onclick: async () => { await invoke('deep_verify'); toast('Le prochain lancement vérifiera chaque fichier'); } }, 'Programmer')),
        el('div', { class: 'field' },
            el('div', { class: 'txt' }, el('b', {}, 'Réinstallation propre'), el('span', {}, 'Supprime entièrement les fichiers du client pour tout retélécharger. À utiliser si le jeu plante sans raison. Vos comptes sont conservés.')),
            el('button', { class: 'btn btn-danger btn-sm', onclick: confirmReinstall }, 'Réinstaller le client')),
        el('div', { class: 'field' },
            el('div', { class: 'txt' }, el('b', {}, 'Journaux du launcher'), el('span', {}, 'Utiles si vous devez signaler un problème.')),
            el('button', { class: 'btn btn-ghost btn-sm', onclick: () => invoke('open_folder', { kind: 'launcher' }).catch(showError) }, icon('folder'), 'Ouvrir')),
    ));
}

function tabAbout(sec) {
    sec.append(el('div', { class: 'about-hero' }, el('img', { src: 'img/icon.png', alt: '' }),
        el('div', {}, el('h3', {}, 'LunarCraft Launcher'), el('p', { class: 'lead', style: 'margin:0' }, `Version ${state.info.version} · moteur Rust`))));
    const status = el('div', { class: 'txt' }, el('b', {}, state.update ? `Version ${state.update.version} disponible` : 'Mises à jour'),
        el('span', {}, state.update ? 'Installez-la en un clic, le launcher redémarre tout seul.' : 'Le launcher se met à jour automatiquement.'));
    const btn = el('button', { class: 'btn btn-gold btn-sm' }, state.update ? 'Installer' : 'Rechercher');
    btn.addEventListener('click', async () => {
        if (state.update) return showUpdate();
        btn.disabled = true; btn.textContent = 'Recherche…';
        await checkUpdate(true);
        btn.disabled = false;
        switchTab('about');
    });
    sec.append(el('div', { class: 'group' }, el('div', { class: 'field' }, status, btn)));
    if (state.update?.notes) sec.append(el('div', { class: 'notes' }, state.update.notes));
    sec.append(el('p', { class: 'lead', style: 'margin-top:24px;font-size:12px' }, 'LunarCraft © 2023-2026 FoudreTeam, Foudremagic. Minecraft est une marque de Mojang AB, ce launcher n\'est pas affilié à Mojang ni à Microsoft.'));
}

// ---------------------------------------------------------------- Branchements

function bindUi() {
    $('loginBtn').addEventListener('click', doLogin);
    $('loginBack').addEventListener('click', () => { showView('home'); });
    $('playBtn').addEventListener('click', play);
    $('cancelBtn').addEventListener('click', () => { $('phaseTitle').textContent = 'Annulation…'; invoke('cancel_launch'); });
    $('logBtn').addEventListener('click', () => openGameLog());
    $('openSettings').addEventListener('click', () => openSettings('account'));
    $('settingsBackdrop').addEventListener('click', closeSettings);
    $('settingsClose').addEventListener('click', closeSettings);
    $('accountChip').addEventListener('click', e => { e.stopPropagation(); toggleAccountMenu(); });
    document.addEventListener('click', e => { if (!e.target.closest('#accountMenu')) toggleAccountMenu(false); });
    $('newsRefresh').addEventListener('click', refreshNews);
    $('updatePill').addEventListener('click', showUpdate);
    for (const t of document.querySelectorAll('.tab')) t.addEventListener('click', () => switchTab(t.dataset.tab));
    document.addEventListener('keydown', e => {
        if (e.key === 'Escape' && !$('modal-root').children.length) closeSettings();
    });

    listen('launch://progress', onLaunchProgress);
    listen('auth://step', onAuthStep);
    listen('auth://begin', () => $('loginSteps').classList.remove('hidden'));
    listen('game://state', onGameState);
    listen('game://exit', onGameExit);
    listen('game://log', g => { if (liveLog && liveLogUuid === g.uuid && document.body.contains(liveLog)) appendLog(liveLog, g.lines); });
    listen('update://progress', ([done, total]) => {
        const pill = $('updatePill');
        pill.querySelector('.bar').style.width = `${total ? (done / total) * 100 : 0}%`;
        pill.querySelector('span').textContent = `Téléchargement ${total ? Math.round((done / total) * 100) : 0}%`;
    });
}

bindUi();
boot();
