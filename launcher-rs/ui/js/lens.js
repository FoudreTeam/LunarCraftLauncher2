// Verre liquide façon Apple : les bords de chaque surface de verre (.lg) réfractent ce qu'il y a
// derrière, comme une lentille épaisse, avec une légère dispersion des couleurs.
//
// Pour chaque taille de surface, on calcule une carte de déplacement à sa forme exacte (rectangle
// aux coins arrondis) : une bande de réfraction de largeur fixe le long du bord, nette au centre.
// Le filtre SVG obtenu est appliqué au calque flouté de la surface (variable CSS --lens).
// Moteur Chromium uniquement (Windows) ; ailleurs, le verre reste simplement dépoli.

const NS = 'http://www.w3.org/2000/svg';
const MAX_FILTERS = 80;

let enabled = false;
let defs = null;
const filters = new Map(); // clé de taille -> id du filtre
const pending = new Set();
let frame = 0;
let seq = 0;

const ro = new ResizeObserver(entries => { for (const e of entries) schedule(e.target); });
const mo = new MutationObserver(muts => {
    for (const m of muts) {
        for (const n of m.addedNodes) {
            if (n.nodeType !== 1) continue;
            if (n.classList.contains('lg')) track(n);
            n.querySelectorAll?.('.lg').forEach(track);
        }
    }
});

function track(el) {
    ro.observe(el);
    schedule(el);
}

function schedule(el) {
    pending.add(el);
    if (!frame) frame = requestAnimationFrame(flush);
}

function flush() {
    frame = 0;
    const list = [...pending];
    pending.clear();
    for (const el of list) apply(el);
}

/** Active ou coupe la réfraction (coupée en « Animations réduites »). */
export function setLens(on) {
    on = !!on;
    if (on === enabled) return;
    enabled = on;
    if (on) {
        if (!defs) {
            const svg = document.createElementNS(NS, 'svg');
            svg.setAttribute('width', '0'); svg.setAttribute('height', '0');
            svg.setAttribute('aria-hidden', 'true');
            svg.style.position = 'absolute';
            defs = document.createElementNS(NS, 'defs');
            svg.append(defs);
            document.body.append(svg);
        }
        document.querySelectorAll('.lg').forEach(track);
        mo.observe(document.body, { childList: true, subtree: true });
    } else {
        mo.disconnect();
        ro.disconnect();
        document.querySelectorAll('.lg').forEach(el => el.style.removeProperty('--lens'));
    }
}

function radiusOf(el, w, h) {
    const v = getComputedStyle(el).borderTopLeftRadius;
    let r = parseFloat(v) || 0;
    if (v.trim().endsWith('%')) r = Math.min(w, h) * r / 100;
    return Math.min(r, w / 2, h / 2);
}

function apply(el) {
    if (!enabled || !el.isConnected) return;
    const w = Math.round(el.offsetWidth), h = Math.round(el.offsetHeight);
    if (w < 8 || h < 8) return;
    const r = Math.round(radiusOf(el, w, h));
    const key = `${w}x${h}r${r}`;
    let id = filters.get(key);
    if (!id) {
        id = makeFilter(w, h, r);
        filters.set(key, id);
        // Les tailles anciennes (fenêtre redimensionnée) sont libérées.
        if (filters.size > MAX_FILTERS) {
            const [oldKey, oldId] = filters.entries().next().value;
            filters.delete(oldKey);
            document.getElementById(oldId)?.remove();
        }
    }
    el.style.setProperty('--lens', `url(#${id})`);
}

/**
 * Carte de déplacement : R = décalage horizontal, G = vertical (128 = aucun). Dans la bande du
 * bord, on va chercher l'image plus vers l'intérieur, de plus en plus fort près du bord : le fond
 * semble courbé par l'épaisseur du verre.
 */
function makeMap(w, h, r, band) {
    // Résolution réduite pour les grandes surfaces (la carte est lissée à l'affichage).
    const s = w * h > 160000 ? 0.5 : 1;
    const cw = Math.max(2, Math.round(w * s)), ch = Math.max(2, Math.round(h * s));
    const c = document.createElement('canvas');
    c.width = cw; c.height = ch;
    const g = c.getContext('2d');
    const img = g.createImageData(cw, ch);
    const data = img.data;
    const hw = w / 2, hh = h / 2;
    for (let j = 0; j < ch; j++) {
        const py = (j + 0.5) / s - hh;
        const ay = Math.abs(py);
        for (let i = 0; i < cw; i++) {
            const px = (i + 0.5) / s - hw;
            const ax = Math.abs(px);
            // Distance signée à un rectangle arrondi (négative à l'intérieur).
            const qx = ax - hw + r, qy = ay - hh + r;
            const ox = Math.max(qx, 0), oy = Math.max(qy, 0);
            const outside = Math.hypot(ox, oy);
            const sdf = outside + Math.min(Math.max(qx, qy), 0) - r;
            const d = -sdf;
            let nx = 0, ny = 0, m = 0;
            if (d < band) {
                // Normale sortante.
                if (qx > 0 && qy > 0) { nx = ox / (outside || 1); ny = oy / (outside || 1); }
                else if (qx > qy) nx = 1; else ny = 1;
                nx *= Math.sign(px) || 1; ny *= Math.sign(py) || 1;
                const t = Math.max(0, d) / band;
                m = Math.pow(1 - t, 2.2);
            }
            const k = (j * cw + i) * 4;
            data[k] = 128 - nx * m * 127;
            data[k + 1] = 128 - ny * m * 127;
            data[k + 2] = 128;
            data[k + 3] = 255;
        }
    }
    g.putImageData(img, 0, 0);
    return c.toDataURL();
}

function el(tag, attrs) {
    const e = document.createElementNS(NS, tag);
    for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
    return e;
}

function makeFilter(w, h, r) {
    const id = `lgf${++seq}`;
    const small = Math.min(w, h);
    const band = Math.max(8, Math.min(30, small * 0.34));
    const scale = Math.round(Math.min(60, band * 2));
    const f = el('filter', {
        id, x: '0', y: '0', width: w, height: h,
        filterUnits: 'userSpaceOnUse', primitiveUnits: 'userSpaceOnUse', 'color-interpolation-filters': 'sRGB',
    });
    f.append(el('feImage', { href: makeMap(w, h, r, band), x: '0', y: '0', width: w, height: h, preserveAspectRatio: 'none', result: 'map' }));
    if (w * h <= 140000) {
        // Dispersion : le rouge est plus dévié que le bleu, comme dans un vrai prisme.
        const channels = [[1, '1 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0'], [0.95, '0 0 0 0 0  0 1 0 0 0  0 0 0 0 0  0 0 0 1 0'], [0.9, '0 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0']];
        channels.forEach(([k, matrix], n) => {
            f.append(el('feDisplacementMap', { in: 'SourceGraphic', in2: 'map', scale: Math.round(scale * k), xChannelSelector: 'R', yChannelSelector: 'G', result: `d${n}` }));
            f.append(el('feColorMatrix', { in: `d${n}`, type: 'matrix', values: matrix, result: `c${n}` }));
        });
        f.append(el('feBlend', { in: 'c0', in2: 'c1', mode: 'screen', result: 'rg' }));
        f.append(el('feBlend', { in: 'rg', in2: 'c2', mode: 'screen' }));
    } else {
        f.append(el('feDisplacementMap', { in: 'SourceGraphic', in2: 'map', scale, xChannelSelector: 'R', yChannelSelector: 'G' }));
    }
    defs.append(f);
    return id;
}
