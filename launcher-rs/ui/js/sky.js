// Ciel étoilé : étoiles qui scintillent, parallaxe à la souris, étoiles filantes.

const BACKGROUNDS = [1, 4, 5, 0, 3, 2].map(i => `img/bg/${i}.webp`);

export function startSky({ calm = false } = {}) {
    const canvas = document.getElementById('stars');
    const ctx = canvas.getContext('2d');
    let w = 0, h = 0, dpr = 1;
    let stars = [];
    let shooting = null;
    let nextShoot = performance.now() + 4000;
    let mouseX = 0, mouseY = 0, px = 0, py = 0;
    let running = true;
    let paused = calm;

    function resize() {
        dpr = Math.min(window.devicePixelRatio || 1, 2);
        w = canvas.clientWidth; h = canvas.clientHeight;
        canvas.width = Math.round(w * dpr); canvas.height = Math.round(h * dpr);
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        const count = Math.round((w * h) / 4200);
        stars = Array.from({ length: count }, () => {
            const depth = Math.random();
            return {
                x: Math.random() * w,
                y: Math.random() * h * 0.92,
                r: 0.35 + depth * 1.25,
                depth,
                tw: Math.random() * Math.PI * 2,
                speed: 0.6 + Math.random() * 1.8,
                hue: Math.random() < 0.12 ? 'gold' : (Math.random() < 0.3 ? 'lav' : 'white'),
            };
        });
        if (paused) draw(performance.now());
    }

    function color(s, a) {
        if (s.hue === 'gold') return `rgba(255, 228, 160, ${a})`;
        if (s.hue === 'lav') return `rgba(205, 190, 255, ${a})`;
        return `rgba(255, 255, 255, ${a})`;
    }

    function draw(t) {
        ctx.clearRect(0, 0, w, h);
        px += (mouseX - px) * 0.04;
        py += (mouseY - py) * 0.04;
        for (const s of stars) {
            const a = paused ? 0.7 : 0.35 + 0.65 * (0.5 + 0.5 * Math.sin(s.tw + t * 0.001 * s.speed));
            const x = s.x + px * s.depth * 14;
            const y = s.y + py * s.depth * 10;
            ctx.beginPath();
            ctx.fillStyle = color(s, a * (0.45 + s.depth * 0.55));
            ctx.arc(x, y, s.r, 0, Math.PI * 2);
            ctx.fill();
            if (s.r > 1.35 && a > 0.85) {
                // Petite croix de lumière sur les étoiles les plus brillantes.
                ctx.strokeStyle = color(s, (a - 0.85) * 2.2);
                ctx.lineWidth = 0.6;
                ctx.beginPath();
                ctx.moveTo(x - s.r * 4, y); ctx.lineTo(x + s.r * 4, y);
                ctx.moveTo(x, y - s.r * 4); ctx.lineTo(x, y + s.r * 4);
                ctx.stroke();
            }
        }
        if (!paused) {
            if (!shooting && t > nextShoot) {
                const fromLeft = Math.random() < 0.5;
                shooting = {
                    x: fromLeft ? Math.random() * w * 0.5 : w * 0.5 + Math.random() * w * 0.5,
                    y: Math.random() * h * 0.35,
                    vx: (fromLeft ? 1 : -1) * (7 + Math.random() * 5),
                    vy: 2.5 + Math.random() * 2,
                    life: 1,
                };
            }
            if (shooting) {
                const s = shooting;
                s.x += s.vx; s.y += s.vy; s.life -= 0.018;
                const tail = 16;
                const g = ctx.createLinearGradient(s.x, s.y, s.x - s.vx * tail, s.y - s.vy * tail);
                g.addColorStop(0, `rgba(255, 244, 210, ${Math.max(s.life, 0)})`);
                g.addColorStop(1, 'rgba(181, 152, 255, 0)');
                ctx.strokeStyle = g; ctx.lineWidth = 1.8; ctx.lineCap = 'round';
                ctx.beginPath(); ctx.moveTo(s.x, s.y); ctx.lineTo(s.x - s.vx * tail, s.y - s.vy * tail); ctx.stroke();
                if (s.life <= 0 || s.x < -200 || s.x > w + 200 || s.y > h) {
                    shooting = null;
                    nextShoot = t + 6000 + Math.random() * 9000;
                }
            }
        }
    }

    function loop(t) {
        if (!running) return;
        if (!paused && !document.hidden) draw(t);
        requestAnimationFrame(loop);
    }

    window.addEventListener('resize', resize);
    window.addEventListener('mousemove', e => {
        mouseX = (e.clientX / window.innerWidth - 0.5) * 2;
        mouseY = (e.clientY / window.innerHeight - 0.5) * 2;
    });
    resize();
    requestAnimationFrame(loop);

    // Captures du serveur en fondu, très atténuées derrière le ciel.
    const holder = document.querySelector('.bg-slides');
    let index = 0;
    let slideTimer = null;
    const slides = BACKGROUNDS.map(src => {
        const d = document.createElement('div');
        d.className = 'slide';
        d.style.backgroundImage = `url(${src})`;
        holder.appendChild(d);
        return d;
    });
    function nextSlide() {
        slides.forEach((s, i) => s.classList.toggle('on', i === index));
        // Relance l'animation de zoom lente sur la nouvelle image.
        const cur = slides[index];
        cur.style.animation = 'none'; void cur.offsetWidth; cur.style.animation = '';
        index = (index + 1) % slides.length;
    }
    nextSlide();
    slideTimer = setInterval(nextSlide, 16000);

    return {
        setCalm(v) {
            paused = v;
            if (v) draw(performance.now());
        },
        stop() { running = false; clearInterval(slideTimer); },
    };
}
