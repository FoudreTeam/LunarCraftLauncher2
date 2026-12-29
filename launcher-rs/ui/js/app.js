// Interface du LunarCraft Launcher.

import { invoke, listen, appWindow, pick, asError } from './api.js';
import { startSky } from './sky.js';
import { t, setLang, lang, locale, resolveLang, applyI18n, localeName } from './i18n.js';
import { setLens } from './lens.js';

const T = window.__TAURI__;

const $ = id => document.getElementById(id);
const sleep = ms => new Promise(r => setTimeout(r, ms));

const state = {
    info: null,
    settings: null,
    accounts: { accounts: [], selected: null },
    server: null,
    status: null,
    news: null,
    launching: false,
    progress: null,
    running: new Set(),
    update: null,
};

let sky = null;

// Images de fond utilisées pour les cartes d'annonces sans illustration.
const CARD_ART = [1, 4, 5, 0, 3, 2].map(i => `img/bg/${i}.webp`);

// ---------------------------------------------------------------- Outils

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

const num = (n, digits = 0) => n.toLocaleString(locale(), { maximumFractionDigits: digits });

function fmtBytes(n) {
    if (!n) return `0 ${t('unit.mb')}`;
    const mb = n / 1048576;
    if (mb >= 1024) return `${num(mb / 1024, 2)} ${t('unit.gb')}`;
    return `${num(mb, mb < 10 ? 1 : 0)} ${t('unit.mb')}`;
}

function fmtDuration(s) {
    if (!isFinite(s) || s <= 0) return '';
    if (s < 60) return `${Math.ceil(s)} ${t('unit.s')}`;
    const m = Math.floor(s / 60);
    return m < 60
        ? `${m} ${t('unit.min')} ${Math.round(s % 60).toString().padStart(2, '0')}`
        : `${Math.floor(m / 60)} ${t('unit.h')} ${m % 60} ${t('unit.min')}`;
}

function fmtDate(iso, short = false) {
    if (!iso) return '';
    const d = new Date(iso);
    if (isNaN(d)) return '';
    return d.toLocaleDateString(locale(), short ? { day: 'numeric', month: 'short' } : { day: 'numeric', month: 'long', year: 'numeric' });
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
    img.src = `https://mc-heads.net/avatar/${encodeURIComponent(uuid)}/${size}`;
}

// ---------------------------------------------------------------- Langue

/** Applique la langue choisie dans les réglages (ou celle du système). */
function applyLanguage() {
    const setting = state.settings?.launcher?.language || 'system';
    const next = resolveLang(setting, state.info?.systemLocale);
    const changed = next !== lang();
    setLang(next);
    applyI18n();
    return changed;
}

/** Redessine tout ce qui contient du texte généré (après un changement de langue). */
function rerenderAll() {
    renderServer();
    renderStatus();
    renderAccount();
    renderNews();
    renderHomeCards();
    renderMods();
    renderUpdatePill();
    if (state.launching && state.progress) onLaunchProgress(state.progress);
    else refreshPlayUi();
    if (currentView === 'settings') switchTab(settingsTab);
    if (currentView === 'login') setLoginLead();
    moveGlider();
}

// ---------------------------------------------------------------- Notifications et fenêtres

function toast(message, kind = 'ok', ms = 3200) {
    const ic = kind === 'err' ? 'warn' : kind === 'info' ? 'info' : 'check';
    const n = el('div', { class: `toast lg ${kind}` }, icon(ic), message);
    $('toasts').appendChild(n);
    setTimeout(() => { n.classList.add('out'); setTimeout(() => n.remove(), 320); }, ms);
}

/**
 * Fenêtre modale. `actions` : [{ label, kind: 'primary'|'ghost'|'danger'|'link', onClick, left }].
 * `onClick` peut renvoyer false pour garder la fenêtre ouverte.
 */
function modal({ title, body = '', icon: ic = 'info', tone = 'info', actions, wide = false, extra = null, dismissable = true }) {
    actions = actions || [{ label: t('play.ok'), kind: 'primary' }];
    const wrap = el('div', { class: 'modal-wrap' });
    const box = el('div', { class: `modal lg${wide ? ' wide' : ''}`, role: 'dialog' });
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
    // Focus sur le bouton principal sans faire défiler : le titre reste visible en premier.
    setTimeout(() => bar.querySelector('.btn-primary')?.focus({ preventScroll: true }), 60);
    return { close, box, body: bodyEl };
}

function showError(err, actions) {
    const e = asError(err);
    return modal({ title: e.title, body: e.message, icon: 'warn', tone: 'danger', actions: actions || [{ label: t('play.ok'), kind: 'primary' }] });
}

// ---------------------------------------------------------------- Fenêtre

function bindWindow() {
    const w = appWindow();
    $('winMin').addEventListener('click', () => w.minimize());
    $('winMax').addEventListener('click', () => w.toggleMaximize());
    $('winClose').addEventListener('click', () => w.close());
    $('topbar').addEventListener('dblclick', e => {
        if (e.target.closest('button, .menu')) return;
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
    // Reflet du verre qui suit la souris.
    let lit = null;
    document.addEventListener('pointermove', e => {
        const g = e.target.closest?.('.lg');
        if (lit && lit !== g) { lit.style.removeProperty('--mx'); lit.style.removeProperty('--my'); }
        lit = g;
        if (!g) return;
        const r = g.getBoundingClientRect();
        g.style.setProperty('--mx', `${e.clientX - r.left}px`);
        g.style.setProperty('--my', `${e.clientY - r.top}px`);
    }, { passive: true });
    document.addEventListener('contextmenu', e => {
        if (!e.target.closest('input, textarea, .logbox, .m-body')) e.preventDefault();
    });
}

// Textes agrandis (Windows > Accessibilité > Taille du texte) : la WebView agrandit tout son
// contenu, la place disponible rétrécit d'autant. On agrandit la fenêtre du même facteur (dans
// la limite de l'écran) ; la mise en page souple du CSS s'occupe du reste.
async function fitWindowToTextScale() {
    try {
        const win = appWindow();
        if (await win.isMaximized?.()) return;
        const [phys, dpi] = await Promise.all([win.innerSize(), win.scaleFactor()]);
        const curW = phys.width / dpi, curH = phys.height / dpi;
        const zoom = curW / window.innerWidth;
        if (!(zoom > 1.05)) return;
        let w = 1200 * zoom, h = 730 * zoom;
        const mon = await T.window.currentMonitor();
        if (mon) {
            const s = mon.scaleFactor || dpi;
            w = Math.min(w, mon.size.width / s * 0.94);
            h = Math.min(h, mon.size.height / s * 0.9);
        }
        // On agrandit seulement : une fenêtre que la personne a déjà agrandie reste telle quelle.
        if (w <= curW + 1 && h <= curH + 1) return;
        w = Math.max(w, curW); h = Math.max(h, curH);
        // La taille minimale (900×580) ne doit pas rendre la fenêtre plus grande que l'écran.
        await win.setMinSize(new T.dpi.LogicalSize(Math.round(Math.min(900, w)), Math.round(Math.min(580, h))));
        await win.setSize(new T.dpi.LogicalSize(Math.round(w), Math.round(h)));
        await win.center();
    } catch (e) {
        console.warn('fitWindowToTextScale', e);
    }
}

// ---------------------------------------------------------------- Vues et navigation

let currentView = null;

function showView(name) {
    for (const v of document.querySelectorAll('.view')) {
        const on = v.id === `view-${name}`;
        v.classList.toggle('active', on);
        v.classList.remove('entering');
        if (on) { void v.offsetWidth; v.classList.add('entering'); }
    }
    currentView = name;
    document.body.classList.toggle('no-nav', name === 'login');
    document.body.dataset.view = name;
    for (const b of document.querySelectorAll('.navtab')) b.classList.toggle('on', b.dataset.view === name);
    moveGlider();
    if (name === 'settings') $('settingsFoot').textContent = t('set.version', { v: state.info?.version ?? '' });
}

/** Pastille animée sous l'onglet actif de la barre du haut. */
function moveGlider() {
    const on = document.querySelector('.navtab.on');
    const g = $('navGlider');
    if (!on) { g.style.opacity = '0'; return; }
    const x = `${on.offsetLeft}px`;
    if (g.dataset.x && g.dataset.x !== x) {
        // Effet « goutte » : la pastille s'étire pendant qu'elle glisse.
        g.classList.remove('squish'); void g.offsetWidth; g.classList.add('squish');
    }
    g.dataset.x = x;
    g.style.opacity = '1';
    g.style.width = `${on.offsetWidth}px`;
    g.style.transform = `translateX(${x})`;
}

function navigate(view) {
    if (view === 'settings') return openSettings(settingsTab || 'account');
    if (view === 'news' && !state.news) refreshNews();
    showView(view);
}

// ---------------------------------------------------------------- Écran de chargement

function splashTitle() {
    const title = $('splashTitle');
    [...'LunarCraft'].forEach((ch, i) => {
        title.append(el('span', { style: `animation-delay:${1.75 + i * 0.06}s` }, ch));
    });
}

function splashStatus(text) {
    $('splashStatus').replaceChildren(el('span', {}, text));
}

// ---------------------------------------------------------------- Accessibilité

const UI_SCALES = [1, 1.1, 1.25, 1.5, 1.75, 2];

/** Zoom de tout le launcher (taille du texte et de l'interface), en plus de celui de Windows. */
async function applyZoom(scale, refit = true) {
    try {
        await T.webview?.getCurrentWebview?.().setZoom(scale);
    } catch (e) {
        console.warn('setZoom', e);
    }
    if (refit) {
        await sleep(60);
        await fitWindowToTextScale();
        moveGlider();
    }
}

function setUiScale(scale) {
    const l = state.settings?.launcher;
    if (!l) return;
    scale = Math.min(2, Math.max(1, Math.round(scale * 100) / 100));
    if (Math.abs((l.uiScale || 1) - scale) < 0.001) return;
    l.uiScale = scale;
    saveSettings();
    applyZoom(scale);
    toast(t('set.a.sizeToast', { v: Math.round(scale * 100) }), 'info', 1600);
    if (currentView === 'settings' && settingsTab === 'access') setTimeout(() => switchTab('access'), 80);
}

function stepUiScale(dir) {
    if (dir === 0) return setUiScale(1);
    const cur = state.settings?.launcher?.uiScale || 1;
    const next = dir > 0
        ? (UI_SCALES.find(v => v > cur + 0.001) ?? 2)
        : ([...UI_SCALES].reverse().find(v => v < cur - 0.001) ?? 1);
    setUiScale(next);
}

/**
 * Taille du texte de Windows changée pendant que le launcher est ouvert : WebView2 agrandit
 * aussitôt le contenu ; on agrandit la fenêtre en conséquence (seulement si le facteur change,
 * pas quand la personne redimensionne elle-même la fenêtre).
 */
function watchTextScale() {
    let last = 0;
    let timer = null;
    const measure = async () => {
        try {
            const win = appWindow();
            const [phys, dpi] = await Promise.all([win.innerSize(), win.scaleFactor()]);
            return phys.width / dpi / window.innerWidth;
        } catch { return 0; }
    };
    measure().then(z => { last = z; });
    window.addEventListener('resize', () => {
        clearTimeout(timer);
        timer = setTimeout(async () => {
            const z = await measure();
            if (z && last && Math.abs(z - last) > 0.04) fitWindowToTextScale();
            if (z) last = z;
        }, 250);
    });
}

/** Interface plus lisible : réglage du launcher, ou préférence de contraste du système. */
function highContrast() {
    return !!state.settings?.launcher?.highContrast || matchMedia('(prefers-contrast: more), (forced-colors: active)').matches;
}

async function boot() {
    setLang(resolveLang('system'));
    applyI18n();
    splashTitle();
    bindWindow();
    sky = startSky();
    // Taille de l'interface choisie dans le launcher : appliquée avant d'afficher la fenêtre.
    try {
        state.settings = await invoke('get_settings');
        document.body.classList.toggle('hc', highContrast());
        if ((state.settings.launcher.uiScale || 1) > 1) await applyZoom(state.settings.launcher.uiScale, false);
    } catch { /* les réglages sont relus plus bas */ }
    fitWindowToTextScale().finally(() => requestAnimationFrame(() => requestAnimationFrame(() => invoke('window_ready'))));

    let msg = 1;
    splashStatus(t('splash.1'));
    const ticker = setInterval(() => splashStatus(t(`splash.${(msg++ % 5) + 1}`)), 1300);
    const minDelay = sleep(3000);

    try {
        const [info, settings, accounts] = await Promise.all([invoke('app_info'), invoke('get_settings'), invoke('get_accounts')]);
        state.info = info; state.settings = settings; state.accounts = accounts;
        applyLanguage();
        document.body.classList.toggle('mac', info.os === 'osx');
        applyCalm();
        for (const uuid of await invoke('running_games')) state.running.add(uuid);
        state.server = await invoke('server_info', { refresh: true });
    } catch (e) {
        clearInterval(ticker);
        await minDelay;
        return splashFail(e);
    }
    checkUpdate(false);
    await minDelay;
    clearInterval(ticker);
    splashStatus(state.server.offline ? t('splash.offline') : t('splash.ready'));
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
        el('button', { class: 'btn btn-primary', onclick: () => location.reload() }, icon('refresh'), t('common.retry')),
    );
}

function enterApp() {
    refreshPlayUi();
    $('splash').classList.add('leaving');
    setTimeout(() => $('splash').remove(), 1200);
    renderServer();
    renderMods();
    renderHomeCards();
    if (state.accounts.accounts.length === 0) {
        openLogin(false);
    } else {
        renderAccount();
        showView('home');
        refreshHomeData();
        validateInBackground();
    }
    setInterval(refreshStatus, 60000);
    window.addEventListener('resize', moveGlider);
    watchTextScale();
}

function applyCalm() {
    const calm = !!state.settings?.launcher?.reducedMotion;
    const hc = highContrast();
    document.body.classList.toggle('calm', calm);
    document.body.classList.toggle('hc', hc);
    // Réfraction du verre : moteur Chromium (Windows) uniquement, coupée en animations réduites
    // et en interface plus lisible.
    const lens = !calm && !hc && state.info?.os === 'windows';
    document.body.classList.toggle('lens', lens);
    setLens(lens);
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
    $('accDot').classList.toggle('hidden', !(a && state.running.has(a.uuid)));
    refreshPlayUi();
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
                toast(t('acc.selected', { name: a.name }));
            },
        }, img, el('span', { class: 'grow' }, a.name), state.running.has(a.uuid) ? el('span', { class: 'badge playing' }, t('acc.playing')) : null,
            a.uuid === state.accounts.selected ? icon('check', 'check') : null));
    }
    menu.append(el('hr'));
    menu.append(el('button', { class: 'item', onclick: () => { toggleAccountMenu(false); openLogin(true); } }, icon('plus', 'ic'), t('acc.add')));
    menu.append(el('button', { class: 'item', onclick: () => { toggleAccountMenu(false); openSettings('account'); } }, icon('users', 'ic'), t('acc.manage')));
    menu.classList.remove('hidden');
}

async function logout(uuid) {
    await invoke('remove_account', { uuid });
    await reloadAccounts();
    if (state.accounts.accounts.length === 0) openLogin(false);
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
    const who = a ? t('acc.expiredOf', { name: a.name }) : t('acc.expiredYour');
    modal({
        title: t('acc.expiredTitle'),
        body: `${t('acc.expiredBody', { who })}\n\n${err?.message || ''}`,
        icon: 'lock', tone: 'warn',
        actions: [
            { label: t('acc.later'), kind: 'link' },
            { label: t('acc.relogin'), kind: 'primary', onClick: async () => { const ok = await doLogin(); if (ok && after) after(); } },
        ],
    });
}

// ---------------------------------------------------------------- Connexion

const STEPS = ['msToken', 'xbl', 'xsts', 'mcToken', 'mcProfile'];

function resetSteps() {
    $('loginSteps').replaceChildren(...STEPS.map((k, i) =>
        el('li', { 'data-step': k, style: `animation-delay:${i * 0.06}s` }, el('span', { class: 'dot' }), t(`step.${k}`), el('small'))));
}

function onAuthStep(e) {
    const li = document.querySelector(`#loginSteps li[data-step="${e.step}"]`);
    if (li) {
        li.className = e.state;
        li.querySelector('small').textContent = e.state === 'retry' ? t('step.retry', { attempt: e.attempt }) : '';
    }
    if (state.launching && STEPS.includes(e.step) && e.state !== 'done') {
        $('phaseSub').textContent = `${t(`step.${e.step}`)}${e.state === 'retry' ? t('step.retryShort') : ''}…`;
    }
}

let loginAdding = false;

function setLoginLead() {
    $('loginLead').textContent = loginAdding ? t('login.leadAdd') : t('login.lead');
}

function openLogin(adding) {
    loginAdding = adding;
    $('loginBack').classList.toggle('hidden', !adding);
    setLoginLead();
    $('loginSteps').classList.add('hidden');
    showView('login');
}

let loginBusy = false;

async function doLogin() {
    if (loginBusy) return false;
    loginBusy = true;
    const btn = $('loginBtn');
    const label = btn.querySelector('.lbl');
    btn.disabled = true;
    label.textContent = t('login.opening');
    resetSteps();
    try {
        const acc = await invoke('login');
        await reloadAccounts();
        toast(t('login.welcome', { name: acc.name }));
        await sleep(450);
        if (currentView === 'login') {
            showView('home');
            refreshHomeData();
        }
        return true;
    } catch (e) {
        const err = asError(e);
        if (err.code === 'login-blank') {
            const win = state.info.os === 'windows';
            showError(err, [
                { label: t('login.logs'), kind: 'link', left: true, onClick: () => { invoke('open_folder', { kind: 'launcher' }); return false; } },
                win && { label: t('login.webview'), kind: 'ghost', onClick: () => { invoke('open_url', { url: 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' }).catch(showError); return false; } },
                { label: t('common.retry'), kind: 'primary', onClick: () => { setTimeout(doLogin, 50); } },
            ].filter(Boolean));
        } else if (err.code !== 'login-cancelled' && err.code !== 'login-open') {
            showError(err, [
                { label: t('play.close'), kind: 'link' },
                { label: t('common.retry'), kind: 'primary', onClick: () => { setTimeout(doLogin, 50); } },
            ]);
        }
        return false;
    } finally {
        loginBusy = false;
        btn.disabled = false;
        label.textContent = t('login.button');
        setTimeout(() => $('loginSteps').classList.add('hidden'), 1200);
    }
}

// ---------------------------------------------------------------- Accueil

function renderServer() {
    const s = state.server;
    if (!s) return;
    $('homeTitle').textContent = s.name || 'LunarCraft';
    $('homeKicker').textContent = t('home.kicker', { version: s.minecraftVersion });
    $('versionText').textContent = t('home.loader', { version: s.minecraftVersion });
    $('modsText').textContent = t('home.mods', { n: s.modCount });
    $('serverVersion').textContent = `Minecraft ${s.minecraftVersion}`;
}

/** Widget du serveur : état, joueurs connectés, latence. */
function renderStatus() {
    const st = state.status;
    const widget = document.querySelector('.server-widget');
    const online = !!(st && st.online);
    widget.classList.toggle('is-online', online);
    $('statusDot').className = `live${st == null ? '' : online ? ' on' : ' off'}`;
    $('statusText').textContent = st == null ? t('w.connecting') : st === false ? t('w.unknown') : online ? t('w.online') : t('w.offline');
    $('playersNow').textContent = online ? num(st.players) : '–';
    $('playersMax').textContent = online ? t('w.of', { max: st.maxPlayers }) : '';
    $('playersBar').style.width = online && st.maxPlayers ? `${Math.min(100, (st.players / st.maxPlayers) * 100)}%` : '0%';
    $('pingText').textContent = online ? `${st.pingMs} ms` : '–';
}

async function refreshStatus() {
    try {
        state.status = await invoke('server_status');
    } catch {
        state.status = false;
    }
    renderStatus();
}

function textOf(html) {
    const d = document.createElement('div');
    d.innerHTML = window.DOMPurify.sanitize(html || '', { ALLOWED_TAGS: ['p', 'br', 'b', 'i', 'em', 'strong'] });
    return d.textContent.trim().replace(/\s+/g, ' ');
}

/** Première image d'une annonce (https uniquement), sinon une capture du serveur. */
function artOf(n, i) {
    const m = /<img[^>]+src=["'](https:\/\/[^"']+)["']/i.exec(n.content || '');
    return m ? m[1] : CARD_ART[i % CARD_ART.length];
}

let newsSeen = '';

function isNew(n) {
    return newsSeen && n.date && n.date > newsSeen;
}

async function refreshNews() {
    try {
        state.news = await invoke('get_news');
        try { newsSeen = localStorage.getItem('lc-news-seen') || ''; } catch { /* stockage indisponible */ }
        try { if (state.news[0]?.date) localStorage.setItem('lc-news-seen', state.news[0].date); } catch { /* ignoré */ }
    } catch {
        state.news = false;
    }
    renderNews();
    renderHomeCards();
}

function newsCard(n, i, big = false) {
    const card = el('button', { class: `art-card${big ? ' big' : ''}`, style: `--d:${0.06 * i}s` },
        el('span', { class: 'art', style: `background-image:url("${artOf(n, i).replace(/"/g, '%22')}")` }),
        el('span', { class: 'art-shade' }),
        el('span', { class: 'art-top' }, isNew(n) ? el('span', { class: 'new' }, t('news.new')) : null, el('span', { class: 'date' }, fmtDate(n.date, !big))),
        el('span', { class: big ? 'art-body lg' : 'art-body' },
            el('span', { class: 'art-title' }, n.title),
            big ? el('span', { class: 'art-text' }, textOf(n.content)) : null));
    card.addEventListener('click', () => openArticle(n));
    return card;
}

/** Widget des annonces de l'accueil : les dernières, en liste compacte. */
function renderHomeCards() {
    const box = $('homeNews');
    box.replaceChildren();
    if (state.news == null) {
        for (let i = 0; i < 3; i++) box.append(el('div', { class: 'w-row skeleton' }));
        return;
    }
    const items = Array.isArray(state.news) ? state.news.slice(0, 4) : [];
    if (items.length === 0) {
        box.append(el('div', { class: 'w-empty' }, state.news === false ? t('news.error') : t('news.empty')));
        return;
    }
    items.forEach((n, i) => {
        const row = el('button', { class: 'w-row', style: `--d:${0.05 * i}s` },
            el('span', { class: 'w-thumb', style: `background-image:url("${artOf(n, i).replace(/"/g, '%22')}")` }),
            el('span', { class: 'w-txt' },
                el('b', {}, n.title),
                el('small', {}, isNew(n) ? el('span', { class: 'new' }, t('news.new')) : null, fmtDate(n.date))));
        row.addEventListener('click', () => openArticle(n));
        box.append(row);
    });
}

function renderNews() {
    const list = $('newsList');
    list.replaceChildren();
    if (state.news == null) {
        for (let i = 0; i < 4; i++) list.append(el('div', { class: 'art-card big skeleton' }));
        return;
    }
    if (state.news === false) return list.append(el('div', { class: 'news-empty glass' }, t('news.error')));
    if (state.news.length === 0) return list.append(el('div', { class: 'news-empty glass' }, t('news.empty')));
    state.news.slice(0, 30).forEach((n, i) => list.append(newsCard(n, i, true)));
}

function openArticle(n) {
    const clean = window.DOMPurify.sanitize(n.content || '', {
        FORBID_TAGS: ['style', 'form', 'input', 'button', 'iframe', 'object', 'embed'],
        FORBID_ATTR: ['style'],
    });
    const body = el('div', { class: 'article' });
    body.innerHTML = clean;
    body.prepend(el('div', { class: 'article-meta' }, [fmtDate(n.date), n.author].filter(Boolean).join(' · ')));
    const actions = [{ label: t('play.close'), kind: 'primary' }];
    if (n.link) actions.unshift({ label: t('news.open'), kind: 'ghost', left: true, onClick: () => { invoke('open_url', { url: n.link }); return false; } });
    modal({ title: n.title, body, icon: 'news', tone: 'info', wide: true, actions });
}

function refreshHomeData() {
    refreshStatus();
    refreshNews();
}

// ---------------------------------------------------------------- Mods

function renderMods() {
    const sec = $('modsPane');
    const s = state.server;
    sec.replaceChildren(
        el('div', { class: 'page-head' }, el('div', {}, el('h2', {}, t('mods.title')), el('p', { class: 'lead' }, t('mods.lead', { n: s?.modCount ?? 0 })))));
    const opts = s?.optionalMods || [];
    if (opts.length === 0) {
        sec.append(el('div', { class: 'group' }, el('div', { class: 'field' }, el('div', { class: 'txt' }, el('span', {}, t('mods.none'))))));
    } else {
        sec.append(el('div', { class: 'group-title' }, t('mods.optional')));
        sec.append(el('div', { class: 'group' }, ...opts.map(m => switchField(m.name, null, m.enabled, async v => {
            m.enabled = v;
            try { await invoke('set_optional_mod', { key: m.key, enabled: v }); } catch (e) { showError(e); }
        }))));
    }
    sec.append(el('button', { class: 'btn btn-ghost', onclick: () => invoke('open_folder', { kind: 'mods' }).catch(showError) }, icon('folder'), t('mods.openFolder')));
}

// ---------------------------------------------------------------- Lancement

function setPlayUi(mode) {
    const btn = $('playBtn');
    btn.classList.remove('idle', 'busy', 'ingame');
    btn.classList.add(mode);
    $('cancelBtn').classList.toggle('hidden', mode !== 'busy');
    $('logBtn').classList.toggle('hidden', mode !== 'ingame');
    $('optionsBtn').classList.toggle('hidden', mode === 'busy');
    $('progress').classList.toggle('on', mode === 'busy');
    $('launchStatus').classList.toggle('busy', mode === 'busy');
    if (mode === 'idle') {
        const others = state.running.size;
        $('playLabel').textContent = t('home.play');
        $('playFill').style.width = '0%';
        $('phaseTitle').textContent = '';
        $('phaseSub').textContent = others > 0
            ? t('play.others', { n: others })
            : state.info?.launchedOnce ? t('play.readySub') : t('play.firstLaunch');
    } else if (mode === 'ingame') {
        const a = selectedAccount();
        $('playLabel').textContent = t('home.playing');
        $('playFill').style.width = '0%';
        $('phaseTitle').textContent = '';
        $('phaseSub').textContent = t('play.ingameSub', { name: a ? a.name : t('play.thisAccount') });
    }
}

/** Met le bouton Jouer dans l'état du compte sélectionné. */
function refreshPlayUi() {
    if (state.launching) return;
    setPlayUi(state.running.has(state.accounts.selected) ? 'ingame' : 'idle');
}

function onLaunchProgress(p) {
    if (!state.launching) return;
    state.progress = p;
    $('phaseTitle').textContent = p.label;
    let sub = p.detail || '';
    if (p.download) {
        const d = p.download;
        const eta = d.speed > 0 ? (d.totalBytes - d.doneBytes) / d.speed : 0;
        sub = `${fmtBytes(d.doneBytes)} / ${fmtBytes(d.totalBytes)}`;
        if (d.speed > 0) sub += ` · ${fmtBytes(d.speed)}/s`;
        if (eta > 1) sub += ` · ${t('play.eta', { t: fmtDuration(eta) })}`;
    }
    if (sub || p.phase !== 'account') $('phaseSub').textContent = sub;
    const pct = Math.max(1, Math.min(100, p.percent));
    $('progressBar').style.width = `${pct}%`;
    $('playFill').style.width = `${pct}%`;
    $('playLabel').textContent = `${Math.floor(pct)} %`;
}

async function play() {
    if (state.launching) return;
    if (state.running.has(state.accounts.selected)) return openGameLog(state.accounts.selected);
    const launchedFor = state.accounts.selected;
    state.launching = true;
    state.progress = null;
    setPlayUi('busy');
    $('playLabel').textContent = '0 %';
    $('playFill').style.width = '0%';
    $('phaseTitle').textContent = t('play.preparing');
    $('phaseSub').textContent = '';
    $('progressBar').style.width = '1%';
    try {
        await invoke('launch_game');
        state.running.add(launchedFor);
        state.launching = false;
        renderAccount();
        if (state.accounts.selected === launchedFor) {
            $('phaseTitle').textContent = t('play.starting');
            $('phaseSub').textContent = t('play.startingSub');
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
            toast(t('play.cancelled'), 'info');
            return;
        case 'auth-none':
            openLogin(false);
            return;
        case 'auth-expired':
        case 'auth-invalid':
            promptRelogin(err, play);
            return;
        case 'java-missing':
            showError(err, [{ label: t('play.close'), kind: 'link' }, { label: t('play.javaSettings'), kind: 'primary', onClick: () => openSettings('java') }]);
            return;
        case 'missing-file':
            showError(err);
            return;
        default:
            showError(err, [
                { label: t('re.button'), kind: 'danger', left: true, onClick: () => { confirmReinstall(); } },
                { label: t('play.close'), kind: 'link' },
                { label: t('common.retry'), kind: 'primary', onClick: () => { setTimeout(play, 50); } },
            ]);
    }
}

function onGameState(s) {
    state.running.add(s.uuid);
    renderAccount();
}

function onGameExit(ex) {
    state.running.delete(ex.uuid);
    renderAccount();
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
    const body = `${t('crash.body', { code: ex.code })}\n${quick ? t('crash.quick') : t('crash.later')}`;
    const actions = [
        { label: t('re.button'), kind: 'danger', left: true, onClick: () => { confirmReinstall(); } },
    ];
    if (ex.crashReport) actions.push({ label: t('crash.report'), kind: 'ghost', onClick: () => { invoke('open_crash_report', { path: ex.crashReport }).catch(showError); return false; } });
    actions.push({ label: t('crash.copy'), kind: 'ghost', onClick: async () => { await navigator.clipboard.writeText(ex.logTail.join('\n')); toast(t('crash.copied')); return false; } });
    actions.push({ label: t('play.close'), kind: 'primary' });
    const box = logBox(ex.logTail);
    const multi = state.accounts.accounts.length > 1;
    modal({ title: multi ? t('crash.titleOf', { name: ex.name }) : t('crash.title'), body, icon: 'warn', tone: 'danger', wide: true, extra: box, actions });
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
        title: acc && state.accounts.accounts.length > 1 ? t('log.titleOf', { name: acc.name }) : t('log.title'), body: '', icon: 'terminal', tone: 'info', wide: true, extra: box,
        actions: [
            { label: t('log.folder'), kind: 'ghost', left: true, onClick: () => { invoke('open_folder', { kind: 'logs' }); return false; } },
            { label: t('play.close'), kind: 'primary', onClick: () => { liveLog = null; } },
        ],
    });
    m.box.parentElement.addEventListener('animationend', () => { if (!document.body.contains(box)) liveLog = null; });
    setTimeout(() => { box.scrollTop = box.scrollHeight; }, 30);
}

// ---------------------------------------------------------------- Mises à jour du launcher

let updateBusy = false;

function renderUpdatePill() {
    const u = state.update;
    $('updatePill').classList.toggle('hidden', !u);
    if (u && !updateBusy) $('updatePill').querySelector('span').textContent = t('upd.pill', { version: u.version });
}

async function checkUpdate(manual) {
    try {
        state.update = await invoke('check_update');
        renderUpdatePill();
        if (manual && !state.update) toast(t('upd.upToDate'), 'ok');
        if (manual && state.update) showUpdate();
        return state.update;
    } catch (e) {
        if (manual) showError(e);
        return null;
    }
}

function showUpdate() {
    const u = state.update;
    if (!u) return;
    const notes = el('div', { class: 'notes' }, u.notes || t('upd.defaultNotes'));
    modal({
        title: `LunarCraft Launcher ${u.version}`,
        body: t('upd.body', { size: u.size ? fmtBytes(u.size) : '' }),
        icon: 'download', tone: 'ok', extra: notes,
        actions: [
            { label: t('upd.later'), kind: 'link' },
            { label: t('upd.now'), kind: 'primary', onClick: () => { installUpdate(); } },
        ],
    });
}

async function installUpdate() {
    if (state.launching || state.running.size > 0) {
        toast(t('upd.waitGame'), 'info');
        return;
    }
    const pill = $('updatePill');
    pill.disabled = true;
    updateBusy = true;
    pill.querySelector('span').textContent = t('upd.downloading');
    try {
        await invoke('install_update');
    } catch (e) {
        pill.disabled = false;
        updateBusy = false;
        renderUpdatePill();
        showError(e);
    }
}

// ---------------------------------------------------------------- Réinstallation

function confirmReinstall() {
    modal({
        title: t('re.title'),
        body: t('re.body', { dir: state.info?.dataDir || '' }),
        icon: 'warn', tone: 'warn',
        actions: [
            { label: t('re.cancel'), kind: 'link' },
            {
                label: t('re.confirm'), kind: 'danger', onClick: async b => {
                    b.disabled = true; b.textContent = t('re.deleting');
                    try {
                        await invoke('clean_reinstall');
                        showView('home');
                        modal({
                            title: t('re.doneTitle'), icon: 'check', tone: 'ok',
                            body: t('re.doneBody'),
                            actions: [{ label: t('upd.later'), kind: 'link' }, { label: t('re.launch'), kind: 'primary', onClick: () => { setTimeout(play, 50); } }],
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
    showView('settings');
    switchTab(tab);
}

function switchTab(tab) {
    settingsTab = tab;
    for (const b of document.querySelectorAll('.tab')) {
        b.classList.toggle('on', b.dataset.tab === tab);
        // Onglets en ligne (fenêtre étroite ou textes agrandis) : l'onglet choisi reste visible.
        if (b.dataset.tab === tab) b.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    }
    const pane = $('settingsPane');
    pane.replaceChildren();
    const section = el('section');
    ({ account: tabAccount, game: tabGame, java: tabJava, access: tabAccess, launcher: tabLauncher, about: tabAbout })[tab](section);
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
    if (immediate) return run();
    saveTimer = setTimeout(run, 350);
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
    head(sec, t('tab.account'), t('set.acc.lead'));
    for (const a of state.accounts.accounts) {
        const sel = a.uuid === state.accounts.selected;
        const img = el('img', { class: 'avatar', alt: '' });
        setAvatar(img, a.uuid, a.name, 88);
        sec.append(el('div', { class: `acc-row${sel ? ' sel' : ''}` }, img,
            el('div', { class: 'name' }, el('b', {}, a.name), el('small', {}, a.uuid)),
            sel ? el('span', { class: 'badge' }, t('set.acc.selected'))
                : el('button', { class: 'btn btn-ghost btn-sm', onclick: async () => { await invoke('select_account', { uuid: a.uuid }); await reloadAccounts(); switchTab('account'); } }, t('set.acc.use')),
            el('button', {
                class: 'btn btn-link', title: t('set.acc.logout'), onclick: () => modal({
                    title: t('set.acc.logoutTitle', { name: a.name }), body: t('set.acc.logoutBody'), icon: 'logout', tone: 'warn',
                    actions: [{ label: t('re.cancel'), kind: 'link' }, { label: t('set.acc.logoutBtn'), kind: 'danger', onClick: async () => { await logout(a.uuid); if (currentView === 'settings') switchTab('account'); } }],
                }),
            }, icon('logout'))));
    }
    sec.append(el('button', { class: 'btn btn-primary', style: 'margin-top:10px', onclick: () => openLogin(true) }, icon('plus'), t('acc.add')));
}

function tabGame(sec) {
    const g = state.settings.game;
    head(sec, t('tab.game'), t('set.game.lead'));
    const w = el('input', { class: 'input num', type: 'number', min: 640, max: 7680, value: g.width });
    const h = el('input', { class: 'input num', type: 'number', min: 480, max: 4320, value: g.height });
    const onRes = () => { g.width = parseInt(w.value) || 1280; g.height = parseInt(h.value) || 720; saveSettings(); };
    w.addEventListener('change', onRes); h.addEventListener('change', onRes);
    sec.append(el('div', { class: 'group' },
        el('div', { class: 'field' }, el('div', { class: 'txt' }, el('b', {}, t('set.game.size')), el('span', {}, t('set.game.sizeDesc'))),
            el('div', { class: 'res-row' }, w, '×', h)),
        switchField(t('set.game.fullscreen'), t('set.game.fullscreenDesc'), g.fullscreen, v => { g.fullscreen = v; saveSettings(); }),
        switchField(t('set.game.autoConnect'), t('set.game.autoConnectDesc'), g.autoConnect, v => { g.autoConnect = v; saveSettings(); }),
        switchField(t('set.game.hide'), t('set.game.hideDesc'), state.settings.launcher.hideWhilePlaying, v => { state.settings.launcher.hideWhilePlaying = v; saveSettings(); }),
    ));
    sec.append(el('div', { class: 'group-title' }, t('set.game.folders')));
    sec.append(el('div', { class: 'group' }, el('div', { class: 'field' },
        el('div', { class: 'txt' }, el('b', {}, t('set.game.openFolder')), el('span', {}, t('set.game.openFolderDesc'))),
        el('div', { class: 'path-row' },
            el('button', { class: 'btn btn-ghost btn-sm', onclick: () => invoke('open_folder', { kind: 'screenshots' }).catch(showError) }, t('set.game.screenshots')),
            el('button', { class: 'btn btn-ghost btn-sm', onclick: () => invoke('open_folder', { kind: 'logs' }).catch(showError) }, t('set.game.logs')),
            el('button', { class: 'btn btn-ghost btn-sm', onclick: () => invoke('open_folder', { kind: 'instance' }).catch(showError) }, icon('folder'), t('set.game.game'))))));
}

function ramSlider(label, value, min, max, reco, onChange) {
    const out = el('b', {}, '');
    const range = el('input', { class: 'range', type: 'range', min, max, step: 256, value });
    const show = () => {
        const v = parseInt(range.value);
        out.textContent = `${num(v / 1024, 2)} ${t('unit.gb')}`;
        range.style.setProperty('--p', `${((v - min) / (max - min)) * 100}%`);
    };
    range.addEventListener('input', show);
    range.addEventListener('change', () => onChange(parseInt(range.value)));
    show();
    const scale = el('div', { class: 'ram-scale' }, el('span', {}, `${(min / 1024).toFixed(0)} ${t('unit.gb')}`), el('span', {}, `${(max / 1024).toFixed(0)} ${t('unit.gb')}`));
    if (reco) {
        const pct = ((reco - min) / (max - min)) * 100;
        scale.append(el('span', { class: 'ram-reco', style: `left:${pct}%` }, t('set.java.reco')));
    }
    return el('div', { class: 'ram' }, el('div', { class: 'ram-top' }, el('span', {}, label), out), range, scale);
}

function tabJava(sec) {
    const j = state.settings.java;
    const info = state.info;
    head(sec, t('tab.java'), t('set.java.lead', { gb: num(info.totalRamMb / 1024, 1) }));
    sec.append(el('div', { class: 'group' },
        el('div', { class: 'field col' }, ramSlider(t('set.java.max'), j.maxRamMb, 1024, info.maxRamMb, info.recommendedRamMb, v => {
            j.maxRamMb = v; if (j.minRamMb > v) j.minRamMb = v; saveSettings();
        })),
        el('div', { class: 'field col' }, ramSlider(t('set.java.min'), j.minRamMb, 512, Math.max(1024, info.maxRamMb), null, v => {
            j.minRamMb = Math.min(v, j.maxRamMb); saveSettings();
        })),
    ));

    sec.append(el('div', { class: 'group-title' }, t('set.java.java')));
    const custom = !!j.executable;
    const pathInput = el('input', { class: 'input', value: j.executable || '', placeholder: t('set.java.path'), readonly: true });
    const cardLauncher = el('label', { class: `radio-card${custom ? '' : ' on'}` },
        el('input', { type: 'radio', name: 'java', checked: !custom }),
        el('div', {}, el('b', {}, t('set.java.bundled')), el('span', {}, t('set.java.bundledDesc'))));
    const cardCustom = el('label', { class: `radio-card${custom ? ' on' : ''}` },
        el('input', { type: 'radio', name: 'java', checked: custom }),
        el('div', { style: 'flex:1;min-width:0' }, el('b', {}, t('set.java.custom')), el('span', {}, t('set.java.customDesc')),
            el('div', { class: 'path-row', style: 'margin-top:10px' }, pathInput,
                el('button', {
                    class: 'btn btn-ghost btn-sm', onclick: async e => {
                        e.preventDefault();
                        const p = await pick({ title: t('set.java.pick'), filters: [{ name: 'Java', extensions: ['exe', ''] }] });
                        if (p) { j.executable = p; pathInput.value = p; await saveSettings(true); switchTab('java'); }
                    },
                }, t('set.java.browse')))));
    cardLauncher.querySelector('input').addEventListener('change', async () => { j.executable = null; await saveSettings(true); switchTab('java'); });
    cardCustom.querySelector('input').addEventListener('change', async () => {
        if (!j.executable) {
            const p = await pick({ title: t('set.java.pick'), filters: [{ name: 'Java', extensions: ['exe', ''] }] });
            if (p) { j.executable = p; await saveSettings(true); }
        }
        switchTab('java');
    });
    sec.append(cardLauncher, cardCustom);

    sec.append(el('div', { class: 'group-title' }, t('set.java.args')));
    const ta = el('textarea', { class: 'input', placeholder: t('set.java.argsPh') });
    ta.value = (j.jvmArgs || []).join('\n');
    ta.addEventListener('change', () => { j.jvmArgs = ta.value.split(/\s+/).filter(Boolean); saveSettings(); });
    sec.append(el('div', { class: 'group' }, el('div', { class: 'field col' }, el('div', { class: 'txt' }, el('span', {}, t('set.java.argsDesc'))), ta)));
}

/** Choix de la langue : système, français ou anglais. */
function languagePicker() {
    const l = state.settings.launcher;
    const current = l.language || 'system';
    const sysName = localeName(state.info?.systemLocale || navigator.language);
    const opts = [
        { v: 'system', label: t('set.l.langSystem', { lang: sysName }), ic: 'globe' },
        { v: 'fr', label: t('set.l.langFr') },
        { v: 'en', label: t('set.l.langEn') },
    ];
    const seg = el('div', { class: 'segmented', role: 'radiogroup' });
    for (const o of opts) {
        seg.append(el('button', {
            class: `seg${o.v === current ? ' on' : ''}`, role: 'radio', 'aria-checked': String(o.v === current),
            onclick: async () => {
                if (l.language === o.v) return;
                l.language = o.v;
                await saveSettings(true);
                if (applyLanguage()) rerenderAll();
                else switchTab('launcher');
            },
        }, o.ic ? icon(o.ic) : null, o.label));
    }
    return el('div', { class: 'field col' },
        el('div', { class: 'txt' }, el('b', {}, t('set.l.language')), el('span', {}, t('set.l.languageDesc'))), seg);
}

function tabAccess(sec) {
    const l = state.settings.launcher;
    head(sec, t('tab.access'), t('set.a.lead'));
    const cur = l.uiScale || 1;
    const seg = el('div', { class: 'segmented sizes', role: 'radiogroup', 'aria-label': t('set.a.size') });
    for (const v of [1, 1.25, 1.5, 1.75, 2]) {
        const on = Math.abs(cur - v) < 0.01;
        seg.append(el('button', {
            class: `seg${on ? ' on' : ''}`, role: 'radio', 'aria-checked': String(on), style: `font-size:${Math.round(12 + (v - 1) * 8)}px`,
            onclick: () => setUiScale(v),
        }, `${Math.round(v * 100)} %`));
    }
    sec.append(el('div', { class: 'group' },
        el('div', { class: 'field col' },
            el('div', { class: 'txt' }, el('b', {}, t('set.a.size')), el('span', {}, t('set.a.sizeDesc'))),
            seg,
            el('div', { class: 'txt' }, el('span', {}, t('set.a.keys')))),
        switchField(t('set.a.hc'), t('set.a.hcDesc'), l.highContrast, v => { l.highContrast = v; saveSettings(); applyCalm(); }),
        switchField(t('set.l.calm'), t('set.l.calmDesc'), l.reducedMotion, v => { l.reducedMotion = v; saveSettings(); applyCalm(); }),
    ));
}

function tabLauncher(sec) {
    const l = state.settings.launcher;
    head(sec, t('tab.launcher'), t('set.l.lead'));
    const dir = el('input', { class: 'input', value: state.info.dataDir, readonly: true });
    sec.append(el('div', { class: 'group' },
        languagePicker(),
        el('div', { class: 'field col' },
            el('div', { class: 'txt' }, el('b', {}, t('set.l.dir')), el('span', {}, t('set.l.dirDesc'))),
            el('div', { class: 'path-row' }, dir,
                el('button', {
                    class: 'btn btn-ghost btn-sm', onclick: async () => {
                        const p = await pick({ directory: true, title: t('set.l.pickDir') });
                        if (!p) return;
                        l.dataDirectory = p; await saveSettings(true);
                        state.info = await invoke('app_info'); dir.value = state.info.dataDir;
                        toast(t('set.l.dirChanged'));
                    },
                }, t('set.l.change')),
                l.dataDirectory ? el('button', {
                    class: 'btn btn-link', onclick: async () => {
                        l.dataDirectory = null; await saveSettings(true);
                        state.info = await invoke('app_info'); switchTab('launcher');
                    },
                }, t('set.l.default')) : null,
                el('button', { class: 'btn btn-ghost btn-sm', onclick: () => invoke('open_folder', { kind: 'data' }).catch(showError) }, icon('folder'), t('set.l.open')))),
        switchField(t('set.l.beta'), t('set.l.betaDesc'), l.allowPrerelease, v => { l.allowPrerelease = v; saveSettings(); }),
    ));
    sec.append(el('div', { class: 'group-title' }, t('set.l.trouble')));
    sec.append(el('div', { class: 'group' },
        el('div', { class: 'field' },
            el('div', { class: 'txt' }, el('b', {}, t('set.l.verify')), el('span', {}, t('set.l.verifyDesc'))),
            el('button', { class: 'btn btn-ghost btn-sm', onclick: async () => { await invoke('deep_verify'); toast(t('set.l.scheduled')); } }, t('set.l.schedule'))),
        el('div', { class: 'field' },
            el('div', { class: 'txt' }, el('b', {}, t('set.l.reinstall')), el('span', {}, t('set.l.reinstallDesc'))),
            el('button', { class: 'btn btn-danger btn-sm', onclick: confirmReinstall }, t('set.l.reinstallBtn'))),
        el('div', { class: 'field' },
            el('div', { class: 'txt' }, el('b', {}, t('set.l.logs')), el('span', {}, t('set.l.logsDesc'))),
            el('button', { class: 'btn btn-ghost btn-sm', onclick: () => invoke('open_folder', { kind: 'launcher' }).catch(showError) }, icon('folder'), t('set.l.open'))),
    ));
}

function tabAbout(sec) {
    sec.append(el('div', { class: 'about-hero' }, el('img', { src: 'img/icon.png', alt: '' }),
        el('div', {}, el('h3', {}, 'LunarCraft Launcher'), el('p', { class: 'lead', style: 'margin:0' }, t('set.about.engine', { v: state.info.version })))));
    const status = el('div', { class: 'txt' }, el('b', {}, state.update ? t('set.about.available', { v: state.update.version }) : t('set.about.updates')),
        el('span', {}, state.update ? t('set.about.availableDesc') : t('set.about.autoDesc')));
    const btn = el('button', { class: 'btn btn-primary btn-sm' }, state.update ? t('set.about.install') : t('set.about.check'));
    btn.addEventListener('click', async () => {
        if (state.update) return showUpdate();
        btn.disabled = true; btn.textContent = t('set.about.checking');
        await checkUpdate(true);
        btn.disabled = false;
        switchTab('about');
    });
    sec.append(el('div', { class: 'group' }, el('div', { class: 'field' }, status, btn)));
    if (state.update?.notes) sec.append(el('div', { class: 'notes' }, state.update.notes));
    sec.append(el('p', { class: 'lead', style: 'margin-top:24px;font-size:12px' }, t('set.about.legal')));
}

// ---------------------------------------------------------------- Branchements

function bindUi() {
    $('loginBtn').addEventListener('click', doLogin);
    $('loginBack').addEventListener('click', () => { showView('home'); });
    $('playBtn').addEventListener('click', play);
    $('optionsBtn').addEventListener('click', () => openSettings('game'));
    $('cancelBtn').addEventListener('click', () => { $('phaseTitle').textContent = t('play.cancelling'); invoke('cancel_launch'); });
    $('logBtn').addEventListener('click', () => openGameLog());
    $('accountChip').addEventListener('click', e => { e.stopPropagation(); toggleAccountMenu(); });
    document.addEventListener('click', e => { if (!e.target.closest('#accountMenu')) toggleAccountMenu(false); });
    $('seeAllNews').addEventListener('click', () => navigate('news'));
    $('newsRefresh').addEventListener('click', () => { state.news = null; renderNews(); refreshNews(); });
    $('updatePill').addEventListener('click', showUpdate);
    for (const b of document.querySelectorAll('.navtab')) b.addEventListener('click', () => navigate(b.dataset.view));
    for (const b of document.querySelectorAll('.tab')) b.addEventListener('click', () => switchTab(b.dataset.tab));
    document.addEventListener('keydown', e => {
        // Ctrl + / Ctrl − / Ctrl 0 : taille de l'interface.
        if ((e.ctrlKey || e.metaKey) && !e.altKey) {
            if (e.key === '+' || e.key === '=' || e.code === 'NumpadAdd') { e.preventDefault(); stepUiScale(1); return; }
            if (e.key === '-' || e.key === '_' || e.code === 'NumpadSubtract') { e.preventDefault(); stepUiScale(-1); return; }
            if (e.key === '0' || e.code === 'Numpad0') { e.preventDefault(); stepUiScale(0); return; }
        }
        if (e.key === 'Escape' && !$('modal-root').children.length && currentView !== 'home' && currentView !== 'login') showView('home');
    });

    listen('launch://progress', onLaunchProgress);
    listen('auth://step', onAuthStep);
    listen('auth://blank-retry', () => toast(t('login.blankRetry'), 'info', 7000));
    listen('auth://begin', () => $('loginSteps').classList.remove('hidden'));
    listen('game://state', onGameState);
    listen('game://exit', onGameExit);
    listen('game://log', g => { if (liveLog && liveLogUuid === g.uuid && document.body.contains(liveLog)) appendLog(liveLog, g.lines); });
    listen('update://progress', ([done, total]) => {
        const pill = $('updatePill');
        pill.querySelector('.bar').style.width = `${total ? (done / total) * 100 : 0}%`;
        pill.querySelector('span').textContent = t('upd.downloadingPct', { pct: total ? Math.round((done / total) * 100) : 0 });
    });
}

bindUi();
boot();
