// La lune du bouton « Jouer » : sa phase suit l'avancement du lancement
// (nouvelle lune → pleine lune), avec une animation fluide entre deux valeurs.

const CX = 100, CY = 100, R = 70;

/** Chemin SVG de la partie éclairée pour une phase entre 0 (nouvelle lune) et 1 (pleine lune). */
export function litPath(phase) {
    const p = Math.min(Math.max(phase, 0), 1);
    if (p <= 0.001) return '';
    if (p >= 0.999) return `M${CX} ${CY - R}A${R} ${R} 0 1 1 ${CX} ${CY + R}A${R} ${R} 0 1 1 ${CX} ${CY - R}Z`;
    const rx = Math.abs(1 - 2 * p) * R;
    const sweep = p < 0.5 ? 0 : 1;
    return `M${CX} ${CY - R}A${R} ${R} 0 0 1 ${CX} ${CY + R}A${rx.toFixed(2)} ${R} 0 0 ${sweep} ${CX} ${CY - R}Z`;
}

export class Moon {
    constructor() {
        this.lit = document.getElementById('moonLit');
        this.glow = document.getElementById('moonGlow');
        this.pct = document.getElementById('playPct');
        this.current = 1;
        this.target = 1;
        this.raf = null;
        this.render();
    }

    /** Fixe la phase (0 à 1). `instant` évite l'animation. */
    set(phase, instant = false) {
        this.target = Math.min(Math.max(phase, 0), 1);
        if (instant) {
            this.current = this.target;
            this.render();
            return;
        }
        if (!this.raf) this.raf = requestAnimationFrame(() => this.tick());
    }

    tick() {
        const diff = this.target - this.current;
        this.current += diff * 0.12;
        if (Math.abs(diff) < 0.0015) this.current = this.target;
        this.render();
        this.raf = this.current !== this.target ? requestAnimationFrame(() => this.tick()) : null;
    }

    render() {
        this.lit.setAttribute('d', litPath(this.current));
        this.glow.style.opacity = String(0.25 + 0.75 * this.current);
        if (this.pct) this.pct.textContent = `${Math.round(this.current * 100)}%`;
    }
}
