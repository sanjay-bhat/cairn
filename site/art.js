// The home page's landscape: mountains at dawn or under stars, and a cairn you can stack.
//
// Every shape comes from numbers computed by site/art/landscape.crn, a Cairn program
// compiled to WebAssembly: ridge heights, the bulges of each stone, where the stars are.
// This file only draws what those numbers say and handles the stacking.

const TAU = Math.PI * 2;
const LAYERS = 5;
const SAMPLES = 140;

// Four skies. Dawn and day go with the page's light theme, dusk and night with the dark
// one; the sky's top colour is the page's background, so the scene has no edge.
const STONES_DARK = ["#2f3946", "#3b4656", "#465263", "#525f71", "#5d6b7e"];
const STONES_PALE = ["#7c899b", "#8b97a8", "#9aa5b4", "#aab3c0", "#b9c1cc"];
export const TIMES = ["dawn", "day", "dusk", "night"];
export const WEATHERS = ["clear", "mist", "snow", "rain"];
const SKIES = {
  dawn: {
    theme: "light",
    sky: ["#f6f4ef", "#f5ead3", "#f1d3a6", "#e9b98a"],
    ridges: ["#e3cfb6", "#c9bcb4", "#9fa3ae", "#6f7a8b", "#3f4a59"],
    mist: [255, 244, 226, 0.5], orb: "#fff6dc", orbGlow: "rgba(255, 214, 140, 0.55)", orbHigh: 0.06,
    stones: STONES_DARK, stoneLight: "rgba(255, 255, 255, 0.16)", stoneShade: "rgba(20, 24, 32, 0.28)",
    flake: "rgba(255, 255, 255, 0.95)", rain: "rgba(70, 86, 108, 0.4)", stars: 0,
  },
  day: {
    theme: "light",
    sky: ["#f6f4ef", "#e9f0f2", "#cfe3ee", "#b9d5e6"],
    ridges: ["#c6d6de", "#a7bcc9", "#8198a8", "#5a7285", "#3a4a59"],
    mist: [255, 255, 255, 0.42], orb: "#fffbe8", orbGlow: "rgba(255, 240, 190, 0.6)", orbHigh: 0.62,
    stones: STONES_DARK, stoneLight: "rgba(255, 255, 255, 0.2)", stoneShade: "rgba(20, 24, 32, 0.26)",
    flake: "rgba(255, 255, 255, 0.95)", rain: "rgba(60, 84, 110, 0.4)", stars: 0,
  },
  dusk: {
    theme: "dark",
    sky: ["#0d0f13", "#1c1830", "#4f2c4c", "#b85a40"],
    ridges: ["#5b3a55", "#452d4a", "#30223a", "#1d1728", "#0d0f13"],
    mist: [255, 150, 110, 0.1], orb: "#ffd9a6", orbGlow: "rgba(255, 140, 80, 0.4)", orbHigh: 0.02,
    stones: STONES_PALE, stoneLight: "rgba(255, 220, 190, 0.22)", stoneShade: "rgba(10, 6, 14, 0.42)",
    flake: "rgba(255, 240, 235, 0.85)", rain: "rgba(230, 190, 200, 0.3)", stars: 50,
  },
  night: {
    theme: "dark",
    sky: ["#0d0f13", "#111624", "#1c2238", "#33304a"],
    ridges: ["#3d4666", "#313a57", "#252d45", "#191f31", "#0d0f13"],
    mist: [140, 155, 200, 0.1], orb: "#f3ecd8", orbGlow: "rgba(190, 200, 255, 0.22)", orbHigh: 0.2,
    stones: STONES_PALE, stoneLight: "rgba(255, 255, 255, 0.22)", stoneShade: "rgba(5, 8, 14, 0.4)",
    flake: "rgba(240, 244, 255, 0.85)", rain: "rgba(170, 190, 230, 0.3)", stars: 150,
  },
};
const SAND = "#d8b46a";

/** The sky that fits the hour: dawn from 5, day from 10, dusk from 17, night from 20. */
export function timeForHour(hour) {
  return hour >= 5 && hour < 10 ? "dawn" : hour >= 10 && hour < 17 ? "day" : hour >= 17 && hour < 20 ? "dusk" : "night";
}

/** The sky for a page theme the visitor picked: the one of that theme nearest the hour. */
export function timeForTheme(theme, hour) {
  if (theme === "light") return hour >= 10 && hour < 17 ? "day" : "dawn";
  return hour >= 16 && hour < 21 ? "dusk" : "night";
}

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
    Weather(seed) {
      const roll = Rand(seed, 950);
      return roll < 0.5 ? 0 : roll < 0.72 ? 1 : roll < 0.87 ? 2 : 3;
    },
    Flake: (seed, i, axis) => Rand(seed + 4219, i * 3 + axis),
    Trail: (seed, step) => Noise(seed + 61, step),
  };
}

/**
 * Starts the scene on `canvas`. `loader` is the path of the compiled program's loader, and
 * `foot` gives the height of the strip at the bottom to keep clear.
 * Returns controls for the page: reseed, add a stone, and what to show in the caption.
 */
export async function startArt({ canvas, loader, seed, time, onChange, foot = () => 0 }) {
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
    time, weather: "clear", flakes: [], shooting: null, nextShot: 6,
    stacked: +(localStorage.getItem("cairn-stacked") || 0),
    tallest: +(localStorage.getItem("cairn-tallest") || 0),
    note: "",
    // The real sky, once /sky answers (sky.js): its time, sun, moon and weather. What the
    // visitor picks with the buttons wins over it.
    place: null, picked: { time: false, weather: false },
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
    state.weather = (!state.picked.weather && state.place?.weather) || WEATHERS[fns.Weather(state.seed)];
    state.flakes = [];
    for (let i = 0; i < 170; i++) {
      state.flakes.push([fns.Flake(state.seed, i, 0), fns.Flake(state.seed, i, 1), fns.Flake(state.seed, i, 2)]);
    }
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
    return SKIES[state.time];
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
    ctx.fillStyle = s.index < 5 ? P.stones[s.index] : s.index % 4 === 1 ? SAND : P.stones[(s.index * 2) % 5];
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

    // The sun, or the moon at night. Where the real sky is known and the visitor hasn't
    // picked another time, it stands where it really is: lower is nearer the horizon, and
    // below it (behind the mountains) it isn't drawn. Otherwise the landscape's own place:
    // above the far peaks, the low sun at dawn, a higher moon at night.
    // On a wide page it stays right of the text column, so nothing is read through it.
    const real = state.place?.time === state.time ? (state.time === "night" ? state.place.moon : state.place.sun) : null;
    const ox = (real
      ? (w < 900 ? 0.12 + real.x * 0.76 : 0.44 + real.x * 0.4)
      : (w < 900 ? 0.15 + state.orb[0] * 1.2 : 0.44 + state.orb[0] * 0.36)) * w + state.pointer * 6;
    const oy = real
      ? L.top + L.band * 0.3 - (Math.min(60, real.alt) / 60) * L.band * 1.05
      : L.top - L.band * (P.orbHigh + state.orb[1] * 0.12);
    const or = Math.max(18, L.band * (state.time === "night" ? 0.06 : state.time === "day" ? 0.07 : 0.09));
    if (!real || real.alt > -6) {
      const lit = real?.lit ?? 1;
      const glow = ctx.createRadialGradient(ox, oy, or * 0.4, ox, oy, or * 6);
      glow.addColorStop(0, P.orbGlow);
      glow.addColorStop(1, "rgba(0,0,0,0)");
      ctx.globalAlpha = 0.25 + 0.75 * lit;
      ctx.fillStyle = glow;
      ctx.fillRect(ox - or * 6, oy - or * 6, or * 12, or * 12);
      ctx.globalAlpha = 1;
      ctx.fillStyle = P.orb;
      if (real?.lit === undefined) {
        ctx.beginPath();
        ctx.arc(ox, oy, or, 0, TAU);
        ctx.fill();
      } else {
        // The real moon's phase: the dark part faint, the lit part bounded by a half
        // circle on its lit side and a half ellipse, the terminator, between.
        ctx.save();
        ctx.translate(ox, oy);
        if (!real.litRight) ctx.scale(-1, 1);
        ctx.globalAlpha = 0.14;
        ctx.beginPath();
        ctx.arc(0, 0, or, 0, TAU);
        ctx.fill();
        ctx.globalAlpha = 1;
        ctx.beginPath();
        ctx.arc(0, 0, or, -Math.PI / 2, Math.PI / 2);
        const gibbous = lit > 0.5;
        ctx.ellipse(0, 0, Math.abs(2 * lit - 1) * or, or, 0, Math.PI / 2, gibbous ? 1.5 * Math.PI : -Math.PI / 2, !gibbous);
        ctx.fill();
        ctx.restore();
      }
    }

    if (state.shooting) {
      const sh = state.shooting, k = sh.t / 0.8;
      const hx = sh.x + sh.dx * k * w * 0.3, hy = sh.y + k * L.band * 0.35;
      const trail = ctx.createLinearGradient(hx, hy, hx - sh.dx * 90, hy - 50);
      trail.addColorStop(0, `rgba(255,255,255,${0.9 * (1 - k)})`);
      trail.addColorStop(1, "rgba(255,255,255,0)");
      ctx.strokeStyle = trail;
      ctx.lineWidth = 1.6;
      ctx.beginPath();
      ctx.moveTo(hx, hy);
      ctx.lineTo(hx - sh.dx * 90, hy - 50);
      ctx.stroke();
    }

    const misty = state.weather === "mist" ? 2.4 : state.weather === "clear" ? 0.7 : 1.2;
    const mistColor = (a) => `rgba(${P.mist[0]}, ${P.mist[1]}, ${P.mist[2]}, ${Math.min(0.9, P.mist[3] * misty * a)})`;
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
        mist.addColorStop(0.55, mistColor(1));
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

    // Snow or rain, over the mountains only: the words above stay clear to read.
    if (state.weather === "snow" || state.weather === "rain") {
      const snow = state.weather === "snow";
      const from = L.top - L.band * 0.55, span = h - from;
      const n = snow ? 150 : 170;
      ctx.lineWidth = 1.1;
      ctx.strokeStyle = P.rain;
      ctx.fillStyle = P.flake;
      for (let i = 0; i < n; i++) {
        const [fx, fy, fs] = state.flakes[i];
        const speed = snow ? 0.035 + fs * 0.05 : 0.5 + fs * 0.5;
        const p = (fy + (still ? 0 : state.t * speed)) % 1;
        const py = from + p * span;
        const fade = Math.min(1, p * 5);
        if (snow) {
          const px = ((fx + Math.sin(state.t * 0.5 + i) * 0.012 + state.t * 0.004) % 1) * w;
          ctx.globalAlpha = fade * (0.45 + fs * 0.55);
          ctx.beginPath();
          ctx.arc(px, py, 1 + fs * 1.8, 0, TAU);
          ctx.fill();
        } else {
          const px = ((fx + p * 0.06) % 1) * w;
          ctx.globalAlpha = fade;
          ctx.beginPath();
          ctx.moveTo(px, py);
          ctx.lineTo(px + 4, py + 13 + fs * 9);
          ctx.stroke();
        }
      }
      ctx.globalAlpha = 1;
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
    // On a clear night, a shooting star now and then.
    if (!still && state.time === "night" && state.weather === "clear") {
      state.nextShot -= dt;
      if (state.shooting) {
        state.shooting.t += dt;
        if (state.shooting.t > 0.8) state.shooting = null;
      } else if (state.nextShot < 0) {
        state.nextShot = 7 + Math.random() * 14;
        state.shooting = { t: 0, x: (0.2 + Math.random() * 0.6) * state.w, y: 70 + Math.random() * 140, dx: Math.random() < 0.5 ? -1 : 1 };
      }
    } else {
      state.shooting = null;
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
      tallest: state.tallest, note: state.note, time: state.time, weather: state.weather,
    };
  }

  compute();
  resize();
  new ResizeObserver(resize).observe(canvas);
  new IntersectionObserver(([e]) => {
    state.visible = e.isIntersecting;
    if (state.visible) kick();
  }).observe(canvas);
  // The page's light/dark switch moves the sky to the nearest one of that theme.
  new MutationObserver(() => {
    const theme = document.documentElement.dataset.theme === "light" ? "light" : "dark";
    if (SKIES[state.time].theme !== theme) {
      // The real sky's time if it fits the theme, else the nearest that does.
      state.time = state.place && SKIES[state.place.time].theme === theme ? state.place.time : timeForTheme(theme, state.place?.hour ?? new Date().getHours());
      onChange?.(info());
    }
    kick();
  }).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  if (!still) {
    addEventListener("pointermove", (e) => {
      state.pointerTo = (e.clientX / innerWidth - 0.5) * -2;
      kick();
    }, { passive: true });
  }

  return {
    info,
    fns,
    addStone,
    /** Moves to another sky; the page's theme follows it. */
    setTime(next) {
      state.picked.time = true;
      state.time = next;
      document.documentElement.dataset.theme = SKIES[next].theme;
      try {
        localStorage.setItem("cairn-theme", SKIES[next].theme);
      } catch {}
      kick();
      onChange?.(info());
    },
    setWeather(next) {
      state.picked.weather = true;
      state.weather = next;
      kick();
      onChange?.(info());
    },
    /**
     * The real sky over the visitor (from sky.js): `time`, `sun`, `moon`, `weather` (any
     * may be missing), and `hour` there. What the visitor has picked stays. The page's
     * theme follows the real time unless the visitor chose a theme before: then the time
     * is the nearest one of that theme.
     */
    setPlace(place, savedTheme) {
      state.place = place;
      if (place.weather && !state.picked.weather) state.weather = place.weather;
      if (place.time && !state.picked.time) {
        const theme = savedTheme || SKIES[place.time].theme;
        state.time = SKIES[place.time].theme === theme ? place.time : timeForTheme(theme, place.hour ?? new Date().getHours());
        document.documentElement.dataset.theme = theme;
      }
      kick();
      onChange?.(info());
    },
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

/** The outline of stone `index`, as an SVG path centred on (cx, cy): the trail's cairns. */
export function stonePath(fns, seed, index, cx, cy, rx, ry) {
  let d = "";
  for (let k = 0; k < 28; k++) {
    const a = k / 28, bulge = 0.86 + fns.Stone(seed, index, a) * 0.28;
    const c = Math.cos(a * TAU), s = Math.sin(a * TAU);
    const x = cx + Math.sign(c) * Math.pow(Math.abs(c), 0.72) * bulge * rx;
    const y = cy + Math.sign(s) * Math.pow(Math.abs(s), 0.82) * (0.9 + (bulge - 1) * 0.5) * ry;
    d += `${k ? "L" : "M"}${x.toFixed(1)} ${y.toFixed(1)}`;
  }
  return d + "Z";
}
