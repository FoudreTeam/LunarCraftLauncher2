// Mini launcher : vérifie et installe les mises à jour du launcher avant de l'ouvrir.

const T = window.__TAURI__;
const $ = id => document.getElementById(id);

function mo(n) {
    return `${(n / 1048576).toLocaleString('fr-FR', { maximumFractionDigits: 1 })} Mo`;
}

function stars() {
    const c = $('stars');
    const g = c.getContext('2d');
    const dpr = window.devicePixelRatio || 1;
    c.width = c.clientWidth * dpr; c.height = c.clientHeight * dpr;
    g.scale(dpr, dpr);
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
        $('msg').textContent = 'Recherche de mises à jour…';
    } else if (s.step === 'downloading') {
        $('msg').textContent = `Mise à jour ${s.version} : téléchargement…`;
        bar.parentElement.classList.add('determinate');
        const pct = s.total ? Math.min(100, (s.done / s.total) * 100) : 0;
        bar.style.width = `${pct}%`;
        $('detail').textContent = s.total ? `${mo(s.done)} / ${mo(s.total)}` : '';
    } else if (s.step === 'installing') {
        $('msg').textContent = `Installation de la version ${s.version}…`;
        bar.parentElement.classList.remove('determinate');
        bar.style.width = '';
        $('detail').textContent = 'Le launcher va redémarrer tout seul.';
    } else if (s.step === 'opening') {
        $('msg').textContent = 'Ouverture du launcher…';
        $('detail').textContent = 'La mise à jour sera proposée dans le launcher.';
    }
});

stars();
requestAnimationFrame(async () => {
    await T.window.getCurrentWindow().show();
    T.core.invoke('bootstrap');
});
