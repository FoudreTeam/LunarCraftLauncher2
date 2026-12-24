// Mini launcher : vérifie et installe les mises à jour du launcher avant de l'ouvrir.

import { t, setLang, resolveLang, locale } from './i18n.js';

const T = window.__TAURI__;
const $ = id => document.getElementById(id);

function mo(n) {
    return `${(n / 1048576).toLocaleString(locale(), { maximumFractionDigits: 1 })} ${t('unit.mb')}`;
}

/** Langue choisie dans le launcher (ou celle du système). */
async function initLanguage() {
    try {
        setLang(await T.core.invoke('ui_language'));
    } catch {
        setLang(resolveLang('system'));
    }
    // Même taille d'interface que le launcher (réglage Accessibilité).
    try {
        const s = await T.core.invoke('get_settings');
        const scale = s?.launcher?.uiScale || 1;
        if (scale > 1) await T.webview?.getCurrentWebview?.().setZoom(scale);
    } catch { /* taille par défaut */ }
    $('msg').textContent = t('boot.starting');
}

function stars() {
    const c = $('stars');
    const g = c.getContext('2d');
    const size = () => {
        const dpr = window.devicePixelRatio || 1;
        c.width = c.clientWidth * dpr; c.height = c.clientHeight * dpr;
        g.setTransform(dpr, 0, 0, dpr, 0, 0);
    };
    size();
    window.addEventListener('resize', () => { size(); list.forEach(s => { s.x = Math.random() * c.clientWidth; s.y = Math.random() * c.clientHeight; }); });
    const list = Array.from({ length: 70 }, () => ({ x: Math.random() * c.clientWidth, y: Math.random() * c.clientHeight, r: 0.3 + Math.random() * 1.1, t: Math.random() * 6 }));
    (function frame(t) {
        g.clearRect(0, 0, c.width, c.height);
        for (const s of list) {
            g.fillStyle = `rgba(255,255,255,${0.25 + 0.6 * (0.5 + 0.5 * Math.sin(s.t + t / 700))})`;
            g.beginPath(); g.arc(s.x, s.y, s.r, 0, Math.PI * 2); g.fill();
        }
        requestAnimationFrame(frame);
    })(0);
}

T.event.listen('bootstrap://status', e => {
    const s = e.payload;
    const bar = $('bar');
    if (s.step === 'checking') {
        $('msg').textContent = t('boot.checking');
    } else if (s.step === 'downloading') {
        $('msg').textContent = t('boot.downloading', { version: s.version });
        bar.parentElement.classList.add('determinate');
        const pct = s.total ? Math.min(100, (s.done / s.total) * 100) : 0;
        bar.style.width = `${pct}%`;
        $('detail').textContent = s.total ? `${mo(s.done)} / ${mo(s.total)}` : '';
    } else if (s.step === 'installing') {
        $('msg').textContent = t('boot.installing', { version: s.version });
        bar.parentElement.classList.remove('determinate');
        bar.style.width = '';
        $('detail').textContent = t('boot.restart');
    } else if (s.step === 'opening') {
        $('msg').textContent = t('boot.opening');
        $('detail').textContent = t('boot.later');
    }
});

// Textes agrandis (Windows > Accessibilité > Taille du texte) : la WebView agrandit tout son
// contenu, la place réelle rétrécit d'autant. On agrandit la fenêtre du même facteur pour que
// rien ne dépasse ; si l'écran est trop petit, la mise en page souple prend le relais.
async function fitWindow() {
    try {
        const win = T.window.getCurrentWindow();
        const [phys, dpi] = await Promise.all([win.innerSize(), win.scaleFactor()]);
        const zoom = phys.width / dpi / window.innerWidth;
        if (!(zoom > 1.05)) return;
        let w = 420 * zoom, h = 300 * zoom;
        const mon = await T.window.currentMonitor();
        if (mon) {
            const s = mon.scaleFactor || dpi;
            w = Math.min(w, mon.size.width / s * 0.9);
            h = Math.min(h, mon.size.height / s * 0.85);
        }
        await win.setSize(new T.dpi.LogicalSize(Math.round(w), Math.round(h)));
        await win.center();
    } catch (e) { console.warn('fitWindow', e); }
}

stars();
requestAnimationFrame(async () => {
    await initLanguage();
    await fitWindow();
    await T.window.getCurrentWindow().show();
    T.core.invoke('bootstrap');
});
