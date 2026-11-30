// The home page's landscape: mountains at dawn or under stars, and a cairn you can stack.
//
// Every shape comes from numbers computed by site/art/landscape.crn, a Cairn program
// compiled to WebAssembly: ridge heights, the bulges of each stone, where the stars are.
// This file only draws what those numbers say and handles the stacking.

const TAU = Math.PI * 2;
const LAYERS = 5;
const SAMPLES = 140;

// Two palettes: the light theme is dawn, the dark theme is night.
const SKIES = {
  light: {
    sky: ["#f6f4ef", "#f5ead3", "#f1d3a6", "#e9b98a"],
    ridges: ["#e3cfb6", "#c9bcb4", "#9fa3ae", "#6f7a8b", "#3f4a59"],
    mist: "rgba(255, 244, 226, 0.5)",
    orb: "#fff6dc", orbGlow: "rgba(255, 214, 140, 0.55)",
    stones: ["#2f3946", "#3b4656", "#465263", "#525f71", "#5d6b7e"],
    stoneLight: "rgba(255, 255, 255, 0.16)", stoneShade: "rgba(20, 24, 32, 0.28)",
    sand: "#d8b46a", stars: 0,
  },
  dark: {
    sky: ["#0d0f13", "#111624", "#1c2238", "#33304a"],
    ridges: ["#3d4666", "#313a57", "#252d45", "#191f31", "#0d0f13"],
    mist: "rgba(140, 155, 200, 0.1)",
    orb: "#f3ecd8", orbGlow: "rgba(190, 200, 255, 0.22)",
    stones: ["#7c899b", "#8b97a8", "#9aa5b4", "#aab3c0", "#b9c1cc"],
    stoneLight: "rgba(255, 255, 255, 0.22)", stoneShade: "rgba(5, 8, 14, 0.4)",
    sand: "#d8b46a", stars: 150,
  },
};

/** The same recipes as landscape.crn, for browsers that can't run it (no Wasm GC). */
function standIn() {
  // BigInt, because a square of a 31-bit number doesn't fit in a JavaScript number.
  const M = 2147483647n;
  const step = (s) => (s * 48271n) % M;
  const fold = (s) => (s * s + 1013904223n) % M;
  const Rand = (seed, i) => {
    const s = (BigInt(seed) * 7919n + BigInt(i) * 104729n + 12345n) % M;
    return Number(step(fold(step(fold(s + 1n))))) / 2147483647;
  };
  const smooth = (t) => t * t * (3 - 2 * t);
  const Noise = (seed, x) => {
    const i = Math.trunc(x), t = x - i;
    const a = Rand(seed, i), b = Rand(seed, i + 1);
    return a + (b - a) * smooth(t);
  };
  return {
    Rand,
    Noise,
    Ridge(seed, layer, x) {
      const jagged = layer < 4 ? (4 - layer) / 4 : 0;
      const peak = (v) => (v < 0.5 ? v * 2 : (1 - v) * 2);
      let h = 0, size = 1, busy = 2 + layer;
      for (let w = 0; w < 4; w++) {
        const v = Noise(seed + layer * 31 + w * 7, x * busy);
        h += (v + (peak(v) - v) * jagged) * size;
        size /= 2;
        busy *= 2;
      }
      return h / 1.875;
    },
    Stone(seed, i, angle) {
      const x = angle * 5, k = Math.trunc(x), t = x - k, s = seed * 13 + i * 101;
      const a = Rand(s, k % 5), b = Rand(s, (k + 1) % 5);
      return a + (b - a) * smooth(t);
    },
    Star: (seed, i, axis) => Rand(seed + 977, i * 3 + axis),
  };
}

/**
 * Starts the scene on `canvas`. `loader` is the path of the compiled program's loader, and
 * `foot` gives the height of the strip at the bottom to keep clear.
 * Returns controls for the page: reseed, add a stone, and what to show in the caption.
 */
export async function startArt({ canvas, loader, seed, onChange, foot = () => 0 }) {
  let fns, real = true;
  try {
    const mod = await import(loader);
    fns = (await mod.instantiate()).exports;
    fns.Ridge(1, 0, 0.5); // throws here rather than mid-frame if something is off
  } catch {
    fns = standIn();
    real = false;
  }

  const ctx = canvas.getContext("2d");
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const state = {
    seed, w: 0, h: 0, dpr: 1, ridges: [], stars: [], pointer: 0, pointerTo: 0,
    stones: [], falling: null, toppling: null, lean: 0, visible: true, t: 0,
    stacked: +(localStorage.getItem("cairn-stacked") || 0),
    tallest: +(localStorage.getItem("cairn-tallest") || 0),
    note: "",
  };

  // ------------------------------------------------------------------- what Cairn computes
  function compute() {
    state.ridges = [];
    for (let l = 0; l < LAYERS; l++) {
      const row = new Float32Array(SAMPLES + 1);
      for (let i = 0; i <= SAMPLES; i++) row[i] = fns.Ridge(state.seed, l, i / SAMPLES);
      state.ridges.push(row);
    }
    state.stars = [];
    for (let i = 0; i < 150; i++) {
      state.stars.push([fns.Star(state.seed, i, 0), fns.Star(state.seed, i, 1), fns.Star(state.seed, i, 2)]);
    }
    state.orb = [fns.Rand(state.seed, 900) * 0.5, fns.Rand(state.seed, 901)];
    baseCairn();
  }

  /** A stone: its outline (pushed in and out by `Stone`), size, and where it rests. */
  function makeStone(index, width, height, dx) {
    const pts = [];
    for (let k = 0; k < 44; k++) {
      const a = k / 44;
      const bulge = 0.86 + fns.Stone(state.seed, index, a) * 0.28;
      // A rounded slab: wider than tall, flatter on top and bottom than an ellipse.
      const c = Math.cos(a * TAU), s = Math.sin(a * TAU);
      const sx = Math.sign(c) * Math.pow(Math.abs(c), 0.72);
      const sy = Math.sign(s) * Math.pow(Math.abs(s), 0.82);
      pts.push([sx * bulge, sy * (0.9 + (bulge - 1) * 0.5)]);
    }
    return { index, pts, width, height, dx, y: 0, vy: 0, rot: 0, vr: 0, vx: 0, ox: 0, squash: 0 };
  }

  function baseCairn() {
    state.stones = [];
    state.lean = 0;
    const widths = [1, 0.8, 0.62, 0.46, 0.3];
    widths.forEach((wd, i) => {
      const dx = (fns.Rand(state.seed, 300 + i) - 0.5) * 0.12;
      state.stones.push(makeStone(i, wd, 0.2 + fns.Rand(state.seed, 320 + i) * 0.05, i === 0 ? 0 : dx));
    });
  }

  // ----------------------------------------------------------------------------- stacking
  function addStone() {
    if (state.falling || state.toppling) return;
    const n = state.stones.length;
    const top = state.stones[n - 1];
    const width = Math.max(0.2, top.width * (0.86 + fns.Rand(state.seed, 400 + n) * 0.2));
    const dx = (fns.Rand(state.seed + state.stacked, 500 + n) - 0.5) * 0.42 * top.width;
    const stone = makeStone(n, width, 0.15 + fns.Rand(state.seed, 420 + n) * 0.07, dx);
    stone.y = -1.6; // above the scene, in stack units
    state.falling = stone;
    state.note = "";
    kick();
  }

  function landed(stone) {
    state.stones.push(stone);
    state.lean += stone.dx / state.stones[state.stones.length - 2].width;
    state.stacked++;
    state.tallest = Math.max(state.tallest, state.stones.length);
    localStorage.setItem("cairn-stacked", state.stacked);
    localStorage.setItem("cairn-tallest", state.tallest);
    const tooTall = state.stones.length >= 13;
    if (Math.abs(state.lean) > 0.55 || tooTall) {
      state.note = tooTall ? "Thirteen stones. The mountain takes it back." : "Too far off balance. Cairns fall; build again.";
      state.toppling = { t: 0, dir: Math.sign(state.lean) || 1 };
      state.stones.forEach((s, i) => {
        s.vx = state.toppling.dir * (0.4 + i * 0.22) + (fns.Rand(state.seed, 600 + i) - 0.5) * 0.5;
        s.vy = -0.6 - fns.Rand(state.seed, 620 + i) * 0.8;
        s.vr = state.toppling.dir * (1 + fns.Rand(state.seed, 640 + i) * 3);
      });
    } else if (Math.abs(state.lean) > 0.36) {
      state.note = "It's leaning…";
    }
    onChange?.(info());
  }

  // ------------------------------------------------------------------------------ drawing
  function resize() {
    const r = canvas.getBoundingClientRect();
    state.dpr = Math.min(devicePixelRatio || 1, 2);
    state.w = Math.max(1, r.width);
    state.h = Math.max(1, r.height);
    canvas.width = Math.round(state.w * state.dpr);
    canvas.height = Math.round(state.h * state.dpr);
    kick();
  }

  function palette() {
    return SKIES[document.documentElement.dataset.theme === "light" ? "light" : "dark"];
  }

  /** Where the scene sits: the horizon band is the bottom part of the canvas. */
  function layout() {
    const { w, h } = state;
    // `foot` is the strip at the bottom that the page's controls cover: it's ground, and
    // the mountains and the cairn stand above it.
    const band = Math.min(h * 0.5, 420);
    return { top: h - band - foot(), band, unit: Math.min(176, Math.max(96, w * 0.125)), cx: w * (w < 900 ? 0.5 : 0.7) };
  }

  function ridgeY(l, i, L) {
    // Far ridges are high and gentle; near ones are low and bold.
    const base = L.top + L.band * (0.34 + l * 0.15);
    const amp = L.band * (0.78 - l * 0.13);
    return base - state.ridges[l][i] * amp;
  }

  function groundAt(x, L) {
    const f = Math.min(1, Math.max(0, x / state.w)) * SAMPLES;
    const i = Math.min(SAMPLES - 1, Math.floor(f)), t = f - i;
    return ridgeY(LAYERS - 1, i, L) * (1 - t) + ridgeY(LAYERS - 1, i + 1, L) * t;
  }

  function drawStone(s, x, y, unit, P) {
    const rx = (s.width * unit) / 2, ry = (s.height * unit) / 2;
    ctx.save();
    ctx.translate(x, y);
    ctx.rotate(s.rot);
    ctx.scale(1 + s.squash * 0.12, 1 - s.squash * 0.18);
    ctx.beginPath();
    s.pts.forEach(([px, py], k) => (k ? ctx.lineTo(px * rx, py * ry) : ctx.moveTo(px * rx, py * ry)));
    ctx.closePath();
    // The first five are the brand's five stones; stones you add take a sand tint in turn.
    ctx.fillStyle = s.index < 5 ? P.stones[s.index] : s.index % 4 === 1 ? P.sand : P.stones[(s.index * 2) % 5];
    ctx.fill();
    ctx.save();
    ctx.clip();
    const g = ctx.createLinearGradient(0, -ry, 0, ry);
    g.addColorStop(0, P.stoneLight);
    g.addColorStop(0.45, "rgba(0,0,0,0)");
    g.addColorStop(1, P.stoneShade);
    ctx.fillStyle = g;
    ctx.fillRect(-rx * 1.3, -ry * 1.3, rx * 2.6, ry * 2.6);
    ctx.restore();
    ctx.restore();
  }

  function draw() {
    const { w, h, dpr } = state;
    const P = palette(), L = layout();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    const sky = ctx.createLinearGradient(0, 0, 0, h);
    sky.addColorStop(0, P.sky[0]);
    sky.addColorStop(Math.max(0.05, (L.top - 80) / h), P.sky[1]);
    sky.addColorStop(Math.min(0.97, (L.top + L.band * 0.35) / h), P.sky[2]);
    sky.addColorStop(1, P.sky[3]);
    ctx.fillStyle = sky;
    ctx.fillRect(0, 0, w, h);

    for (let i = 0; i < P.stars; i++) {
      const [sx, sy, sb] = state.stars[i];
      const tw = still ? 1 : 0.65 + 0.35 * Math.sin(state.t * (0.6 + sb * 1.6) + i);
      ctx.globalAlpha = (0.25 + sb * 0.7) * tw;
      ctx.fillStyle = "#fff";
      ctx.beginPath();
      ctx.arc(sx * w, sy * (L.top + L.band * 0.3), 0.5 + sb * 1.1, 0, TAU);
      ctx.fill();
    }
    ctx.globalAlpha = 1;

    // The sun at dawn, or the moon.
    // Above the far peaks: the low sun at dawn, a higher moon at night.
    // On a wide page it stays right of the text column, so nothing is read through it.
    const ox = (w < 900 ? 0.15 + state.orb[0] * 1.2 : 0.44 + state.orb[0] * 0.36) * w + state.pointer * 6;
    const oy = L.top - L.band * (P.stars ? 0.12 + state.orb[1] * 0.16 : 0.02 + state.orb[1] * 0.12);
    const or = Math.max(18, L.band * (P.stars ? 0.06 : 0.09));
    const glow = ctx.createRadialGradient(ox, oy, or * 0.4, ox, oy, or * 6);
    glow.addColorStop(0, P.orbGlow);
    glow.addColorStop(1, "rgba(0,0,0,0)");
    ctx.fillStyle = glow;
    ctx.fillRect(ox - or * 6, oy - or * 6, or * 12, or * 12);
    ctx.fillStyle = P.orb;
    ctx.beginPath();
    ctx.arc(ox, oy, or, 0, TAU);
    ctx.fill();

    for (let l = 0; l < LAYERS; l++) {
      const shift = state.pointer * (l + 1) * 3.2;
      ctx.beginPath();
      ctx.moveTo(-40, h + 2);
      for (let i = 0; i <= SAMPLES; i++) ctx.lineTo((i / SAMPLES) * (w + 80) - 40 + shift, ridgeY(l, i, L));
      ctx.lineTo(w + 40, h + 2);
      ctx.closePath();
      ctx.fillStyle = P.ridges[l];
      ctx.fill();
      if (l < LAYERS - 1) {
        // Mist pooled in the valley behind the next ridge, drifting.
        const my = L.top + L.band * (0.36 + l * 0.15);
        const drift = still ? 0 : Math.sin(state.t * 0.07 + l * 1.7) * 60;
        const mist = ctx.createLinearGradient(0, my - L.band * 0.1, 0, my + L.band * 0.16);
        mist.addColorStop(0, "rgba(0,0,0,0)");
        mist.addColorStop(0.55, P.mist);
        mist.addColorStop(1, "rgba(0,0,0,0)");
        ctx.save();
        ctx.translate(drift, 0);
        ctx.fillStyle = mist;
        ctx.fillRect(-80, my - L.band * 0.1, w + 160, L.band * 0.26);
        ctx.restore();
      }
    }

    // The cairn, standing on the nearest ridge.
    const cx = L.cx + state.pointer * LAYERS * 3.2;
    const sway = still || state.toppling ? 0 : Math.sin(state.t * 1.3) * state.lean * 0.035;
    let y = groundAt(L.cx, L) + 4;
    let x = cx;
    state.stones.forEach((s, i) => {
      const hgt = s.height * L.unit;
      x += s.dx * L.unit;
      const cy = y - hgt / 2;
      const lean = sway * i * L.unit * 0.5;
      if (state.toppling) drawStone(s, x + s.ox * L.unit, cy + s.y * L.unit, L.unit, P);
      else drawStone({ ...s, rot: sway * i * 0.5 }, x + lean, cy, L.unit, P);
      y -= hgt * 0.86;
    });
    if (state.falling) {
      const f = state.falling;
      drawStone(f, x + f.dx * L.unit, y - (f.height * L.unit) / 2 + f.y * L.unit, L.unit, P);
    }
  }

  // ---------------------------------------------------------------------------- animation
  let last = 0, running = false;
  function frame(now) {
    const dt = Math.min(0.05, (now - last) / 1000 || 0.016);
    last = now;
    state.t += dt;
    state.pointer += (state.pointerTo - state.pointer) * Math.min(1, dt * 4);
    let busy = false;
    if (state.falling) {
      const f = state.falling;
      f.vy += 9 * dt;
      f.y += f.vy * dt;
      if (f.y >= 0) {
        f.y = 0;
        f.squash = 1;
        state.falling = null;
        landed(f);
      }
      busy = true;
    }
    for (const s of state.stones) {
      if (s.squash > 0.01) {
        s.squash *= Math.pow(0.002, dt);
        busy = true;
      }
    }
    if (state.toppling) {
      state.toppling.t += dt;
      for (const s of state.stones) {
        s.vy += 7 * dt;
        s.y += s.vy * dt;
        s.ox += s.vx * dt;
        s.rot += s.vr * dt;
      }
      if (state.toppling.t > 1.7) {
        state.toppling = null;
        baseCairn();
        onChange?.(info());
      }
      busy = true;
    }
    draw();
    running = state.visible && (busy || !still);
    if (running) requestAnimationFrame(frame);
  }
  function kick() {
    if (!running) {
      running = true;
      last = performance.now();
      requestAnimationFrame(frame);
    }
  }

  function info() {
    return {
      real, seed: state.seed, height: state.stones.length, stacked: state.stacked,
      tallest: state.tallest, note: state.note,
    };
  }

  compute();
  resize();
  new ResizeObserver(resize).observe(canvas);
  new IntersectionObserver(([e]) => {
    state.visible = e.isIntersecting;
    if (state.visible) kick();
  }).observe(canvas);
  new MutationObserver(kick).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  if (!still) {
    addEventListener("pointermove", (e) => {
      state.pointerTo = (e.clientX / innerWidth - 0.5) * -2;
      kick();
    }, { passive: true });
  }

  return {
    info,
    addStone,
    reseed(next) {
      state.seed = next;
      state.note = "";
      state.falling = state.toppling = null;
      compute();
      kick();
      onChange?.(info());
    },
  };
}
