// What a tape looks like. Nobody has given us the posters, so every box is drawn here, from
// what is known of its film: its kind, its year, its people, and its number for luck.

/** A row of numbers from 0 to 1 that is always the same for one film. */
export const luck = (seed) => {
  let s = (seed * 2654435761) >>> 0 || 1;
  return () => {
    s ^= s << 13; s >>>= 0;
    s ^= s >>> 17;
    s ^= s << 5; s >>>= 0;
    return s / 4294967296;
  };
};

const SLAB = 'Rockwell, "Roboto Slab", "Courier New", serif';
const FAT = '"Cooper Black", "Arial Rounded MT Bold", Impact, sans-serif';
const TALL = 'Impact, "Haettenschweiler", "Arial Narrow Bold", sans-serif';
const FINE = 'Didot, "Bodoni 72", "Bodoni MT", Georgia, serif';
const OLD = '"Big Caslon", Baskerville, "Book Antiqua", Georgia, serif';
const CLEAN = 'Futura, "Century Gothic", "Trebuchet MS", sans-serif';
const HAND = '"Snell Roundhand", "Brush Script MT", "Segoe Script", cursive';
const CLAW = 'Trattatello, Chalkduster, "Chiller", Papyrus, fantasy';
const TYPED = '"American Typewriter", "Courier New", monospace';
const STONE = 'Copperplate, "Copperplate Gothic Bold", Optima, serif';

// Each kind of film: its lettering, its picture, and its colours (box, letters, picture, and
// one more).
const KINDS = {
  Drama: [FINE, "horizon", ["#e8dcc4 #1d1a16 #b5482f #5f7f86", "#23323f #f2e6cf #e0a458 #8fb3b8", "#7a2e2a #f7e7cf #f0b98a #2c1512", "#d9c8a9 #2a211a #4d6a59 #c4703f", "#3c3a34 #f4ead6 #c9b27c #8b4a3a", "#aebfb8 #17211f #f4efe1 #7a4e3c"]],
  Comedy: [FAT, "grin", ["#ffd23f #b3202a #ffffff #1f6fb2", "#ff7f51 #fff6df #2b2d6e #ffd23f", "#69c5c1 #14314a #ffffff #ff5a5f", "#f7f3e3 #e4572e #17bebb #ffc914", "#f49ac1 #3a1140 #ffffff #ffd23f", "#8ac926 #15300a #ffffff #ff595e"]],
  Action: [TALL, "blast", ["#111417 #ffb000 #ff4b1f #ffe9b0", "#b3131b #fff2d8 #ffb000 #2a0507", "#1c2f4a #ffffff #ff6b2c #9fc3e6", "#d95d0f #17110c #ffd166 #7a1e05", "#30343a #f4f4ef #e6322c #8d99a6"]],
  Adventure: [SLAB, "ridges", ["#e9b44c #40210f #9b2915 #50a2a7", "#1d5c63 #fff1d0 #f2a541 #0b2b30", "#c8553d #fff4dd #ffd5a1 #588b8b", "#f1dca7 #3a2a18 #997b4e #3f6c51"]],
  Horror: [CLAW, "moon", ["#0c0a0d #e31b23 #e8e2cf #3b0b10", "#1a0f1f #b7f06d #d9f7a8 #3f1d4a", "#e4dfd0 #8f0d12 #17100f #6d6a5b", "#2b0406 #ffd9a0 #ff3b1d #0c0102", "#10201c #d7f5e5 #6fbf9a #050c0a"]],
  Crime: [TYPED, "blinds", ["#1b1b1f #f0e2b6 #d9a441 #54515a", "#6b1d1d #f3e7cd #111111 #d8b26e", "#c9c2b0 #1c1a18 #7c1f1b #59564e", "#23343b #e9e2cf #e2b04a #0d161a"]],
  Thriller: [TALL, "blinds", ["#101820 #f2f2e9 #f2542d #38505f", "#e7e2d5 #16151a #c81d25 #7b7a75", "#2d3142 #f6f1e4 #ef8354 #8f95a8", "#0f2e2c #e9f5ec #d6d84a #061514"]],
  Animation: [FAT, "creature", ["#4cc9f0 #1b1b4b #ffffff #f72585", "#ffca3a #5b1a8b #ffffff #ff595e", "#b8f2a0 #17402a #ffffff #ff7b54", "#ff99c8 #3d1b52 #ffffff #5bc0eb", "#f9f7ff #3a2fbf #ff9f1c #2ec4b6"]],
  Fantasy: [STONE, "castle", ["#27214f #ffe7a3 #f1b24a #7d6fc2", "#0f3d3e #f3f0d7 #e2a76f #4f9d8f", "#5b1e3f #ffe3c2 #ffc145 #a8577e", "#dfe6cf #2f2b4a #8069a8 #e0a63c"]],
  Romance: [HAND, "pair", ["#f6cfc7 #7c1d2e #d8455a #fff5ee", "#a4243b #fff0e6 #ffb4a2 #5c0f1e", "#fdf3e1 #a4343a #f0a6a0 #6a8d92", "#324a6d #ffeadb #f5a9a0 #16243a"]],
  "Science Fiction": [CLEAN, "planet", ["#0a1128 #e9fbff #ff9f1c #2f6690", "#e9ecef #12263a #ef233c #8d99ae", "#1b0f2e #ffe9c9 #ff5d5d #6b4fa0", "#06302b #d8fff1 #f7b801 #1f7a6b", "#f45d01 #fffbe6 #15213f #ffc15e"]],
  Documentary: [CLEAN, "lens", ["#f2efe6 #1a1a1a #e2352b #a9a496", "#21443c #f2f0e2 #e9c46a #0c1f1a", "#cfd8d7 #1d2b2a #ff6b35 #7f9291"]],
  Family: [FAT, "balloon", ["#8fd3f4 #1d3557 #ffffff #ff6b6b", "#ffe066 #7b2d26 #ffffff #4ea8de", "#c7f0bd #234d2c #ffffff #ff8fab"]],
  Mystery: [OLD, "lamp", ["#1f2a30 #f5e4b8 #f5c04a #40555f", "#4a2c40 #f7e9d7 #e9b872 #1f1019", "#d8d0b8 #24231d #38614f #8c8468"]],
  Music: [CLEAN, "record", ["#e63946 #fff3e2 #111111 #ffd166", "#1d1d1f #ffd60a #f72585 #4a4a50", "#ff9f1c #2b0f2f #ffffff #2ec4b6"]],
  Western: [SLAB, "mesa", ["#e08e45 #3a1408 #f7dba7 #8c2f1b", "#f0d9a8 #5a1a0c #cf5c36 #7a8b74", "#6b2412 #ffe2a9 #f3a712 #2e0d05"]],
  History: [OLD, "columns", ["#c9ad7c #2b1c10 #f3e7cc #7a3b1d", "#5c2323 #f3e2bd #d7a94b #270c0c", "#e7e0d0 #2d2a4a #a4804a #7f7a94"]],
  War: [STONE, "lights", ["#3d4431 #efe6c8 #d9b75b #1b1f15", "#8a7f5c #1c1a12 #f0e7c5 #4d4730", "#23292e #e8e2d0 #cc4b2c #56616a"]],
};
const OTHER = [CLEAN, "lens", ["#efe9da #22201c #cf4a30 #8aa1a0", "#33415c #f6f0df #f4b942 #17213a"]];

// Each picture is drawn six ways, and a film keeps the one it was dealt.
const TAKES = 6;
const looks = new Map();
/** A film's lettering, picture and colours. */
export const look = (film) => {
  let it = looks.get(film.id);
  if (it) return it;
  const r = luck(film.id);
  const kind = film.genres.split("|")[0];
  const [font, picture, colors] = KINDS[kind] ?? OTHER;
  const [box, ink, art, more] = colors[Math.floor(r() * colors.length)].split(" ");
  it = { kind, font, picture, take: Math.floor(r() * TAKES), box, ink, art, more, caps: r() < 0.6 && font !== HAND, slant: font === TALL && r() < 0.5 };
  looks.set(film.id, it);
  return it;
};

const lettered = (film, l) => (l.caps ? film.title.toUpperCase() : film.title);

/** Writes a title along a strip `w` by `h`, in white, as large as fits. */
export const spine = (c, film, x, y, w, h) => {
  const l = look(film);
  const text = lettered(film, l);
  let size = h * 0.74;
  const font = () => `${l.slant ? "italic " : ""}${l.font === FINE || l.font === CLEAN || l.font === OLD ? "bold " : ""}${size}px ${l.font}`;
  c.font = font();
  const wide = c.measureText(text).width;
  const squeeze = Math.min(1, w / wide);
  if (squeeze < 0.62) { size *= Math.max(0.5, squeeze / 0.62); c.font = font(); }
  c.save();
  c.translate(x + w / 2, y + h / 2);
  c.scale(Math.min(1, w / c.measureText(text).width), 1);
  c.fillText(text, 0, h * 0.03);
  c.restore();
};

// The pictures. Each is drawn on a box 100 wide and `h` high, in the film's own colours.
const dot = (c, x, y, r, color) => { c.fillStyle = color; c.beginPath(); c.arc(x, y, r, 0, 7); c.fill(); };
const shape = (c, color, ...at) => { c.fillStyle = color; c.beginPath(); at.forEach(([x, y], i) => (i ? c.lineTo(x, y) : c.moveTo(x, y))); c.closePath(); c.fill(); };
const someone = (c, x, y, s, color) => {
  dot(c, x, y - s * 0.88, s * 0.13, color);
  shape(c, color, [x - s * 0.17, y - s * 0.72], [x + s * 0.17, y - s * 0.72], [x + s * 0.12, y - s * 0.34], [x + s * 0.13, y], [x + s * 0.03, y], [x, y - s * 0.3], [x - s * 0.03, y], [x - s * 0.13, y], [x - s * 0.12, y - s * 0.34]);
};
const PICTURES = {
  horizon: (c, h, l, r) => {
    const y = h * (0.6 + r() * 0.12);
    dot(c, 20 + r() * 60, y - r() * h * 0.25, 14 + r() * 16, l.art);
    c.fillStyle = l.more;
    c.fillRect(0, y, 100, h - y);
    c.globalAlpha = 0.35;
    for (let i = 0; i < 6; i++) { c.fillStyle = l.box; c.fillRect(0, y + 5 + i * i * 1.6, 100, 0.7 + i * 0.35); }
    c.globalAlpha = 1;
    const x = 25 + r() * 50;
    someone(c, x, y + 5, 20, l.ink);
    if (r() < 0.45) someone(c, x + 9 + r() * 22, y + 5, 19, l.ink);
  },
  grin: (c, h, l, r) => {
    c.save();
    c.translate(50, h * 0.6);
    for (let i = 0; i < 18; i += 2) { c.rotate((Math.PI * 2) / 9); shape(c, l.more, [0, 0], [-22, -120], [22, -120]); }
    c.restore();
    const y = h * 0.6;
    dot(c, 50, y, 33, l.art);
    c.fillStyle = l.ink;
    if (r() < 0.5) {
      c.beginPath(); c.roundRect(20, y - 16, 26, 14, 5); c.roundRect(54, y - 16, 26, 14, 5); c.rect(44, y - 13, 12, 3); c.fill();
    } else { dot(c, 38, y - 10, 5, l.ink); dot(c, 62, y - 10, 5, l.ink); }
    c.beginPath(); c.arc(50, y + 3, 22, 0, Math.PI); c.closePath(); c.fill();
    c.save(); c.clip(); c.fillStyle = l.art; c.fillRect(20, y, 60, 8); dot(c, 50 + r() * 10, y + 27, 11, "#e2455a"); c.restore();
  },
  blast: (c, h, l, r) => {
    const x = 30 + r() * 40;
    const y = h * (0.5 + r() * 0.15);
    for (const [size, color] of [[62, l.more], [46, l.art], [24, l.ink]]) {
      const n = 13 + Math.floor(r() * 6);
      const at = [];
      for (let i = 0; i < n * 2; i++) {
        const a = (i / (n * 2)) * Math.PI * 2;
        const d = i % 2 ? size * 0.5 : size * (0.8 + r() * 0.4);
        at.push([x + Math.cos(a) * d, y + Math.sin(a) * d]);
      }
      shape(c, color, ...at);
    }
    c.save();
    c.translate(100 - x, h * 0.93);
    c.rotate(-0.12 + r() * 0.2);
    someone(c, 0, 0, 44, l.box);
    c.fillStyle = l.box;
    c.fillRect(4, -30, 22, 3.4);
    c.restore();
    c.fillStyle = l.box;
    c.fillRect(0, h * 0.93, 100, h);
  },
  ridges: (c, h, l, r) => {
    dot(c, 65 + r() * 20, h * 0.42, 13, l.ink);
    [l.art, l.more, l.ink].forEach((color, k) => {
      const at = [[-5, h]];
      for (let x = -5; x <= 105; x += 11) at.push([x, h * (0.55 + k * 0.13) - r() * (24 - k * 5)]);
      at.push([105, h]);
      shape(c, color, ...at);
    });
    c.strokeStyle = l.box; c.lineWidth = 1.4; c.setLineDash([3, 3]);
    c.beginPath(); c.moveTo(8, h * 0.97); c.bezierCurveTo(60, h * 0.95, 20, h * 0.82, 70 + r() * 20, h * 0.76); c.stroke(); c.setLineDash([]);
  },
  moon: (c, h, l, r) => {
    const y = h * 0.52;
    dot(c, 50, y, 34, l.art);
    if (r() < 0.5) {
      shape(c, l.box, [22, y], [50, y - 16], [78, y], [50, y + 16]);
      dot(c, 50, y, 11, l.ink); dot(c, 50, y, 5, l.box); dot(c, 53, y - 4, 2, l.art);
    }
    c.strokeStyle = l.more; c.lineCap = "round";
    const branch = (x, yy, a, size, w) => {
      if (size < 3) return;
      const nx = x + Math.cos(a) * size;
      const ny = yy + Math.sin(a) * size;
      c.lineWidth = w; c.beginPath(); c.moveTo(x, yy); c.lineTo(nx, ny); c.stroke();
      branch(nx, ny, a - 0.25 - r() * 0.5, size * 0.72, w * 0.65);
      branch(nx, ny, a + 0.2 + r() * 0.5, size * 0.68, w * 0.65);
    };
    branch(r() < 0.5 ? 14 : 86, h + 4, -Math.PI / 2, 30, 6);
    c.fillStyle = l.more; c.fillRect(0, h * 0.95, 100, h);
  },
  blinds: (c, h, l, r) => {
    c.save();
    c.translate(0, h * 0.34); c.transform(1, -0.14, 0, 1, 0, 6);
    for (let i = 0; i < 13; i++) { c.fillStyle = i % 2 ? l.box : l.art; c.fillRect(-5, i * 7.6, 110, 5.2); }
    c.restore();
    const x = 32 + r() * 36;
    c.fillStyle = l.more;
    shape(c, l.more, [x - 34, h], [x - 26, h * 0.76], [x - 8, h * 0.7], [x + 8, h * 0.7], [x + 26, h * 0.76], [x + 34, h]);
    c.beginPath(); c.ellipse(x, h * 0.6, 11, 15, 0, 0, 7); c.fill();
    if (r() < 0.65) { c.beginPath(); c.ellipse(x, h * 0.535, 23, 3.4, -0.06, 0, 7); c.fill(); c.beginPath(); c.roundRect(x - 13, h * 0.44, 26, 16, 5); c.fill(); }
  },
  creature: (c, h, l, r) => {
    dot(c, 15 + r() * 70, h * 0.42, 9 + r() * 8, l.art);
    const y = h * 0.92;
    const w = 26 + r() * 10;
    const tall = 44 + r() * 26;
    c.fillStyle = l.more;
    c.beginPath(); c.moveTo(50 - w, y); c.bezierCurveTo(50 - w * 1.1, y - tall * 1.3, 50 + w * 1.1, y - tall * 1.3, 50 + w, y); c.fill();
    for (const s of [-1, 1]) if (r() < 0.8) shape(c, l.more, [50 + s * w * 0.5, y - tall * 0.8], [50 + s * w * 0.95, y - tall * 1.25], [50 + s * w * 0.85, y - tall * 0.6]);
    const n = r() < 0.25 ? 1 : r() < 0.8 ? 2 : 3;
    for (let i = 0; i < n; i++) { const x = 50 + (i - (n - 1) / 2) * 17; dot(c, x, y - tall * 0.66, 8.5, "#fff"); dot(c, x + 2, y - tall * 0.64, 4, l.ink); }
    c.strokeStyle = l.ink; c.lineWidth = 2.4; c.lineCap = "round"; c.beginPath(); c.arc(50, y - tall * 0.42, 9, 0.2, Math.PI - 0.2); c.stroke();
    c.fillStyle = l.art; c.fillRect(0, y, 100, h);
  },
  castle: (c, h, l, r) => {
    dot(c, 24 + r() * 50, h * 0.42, 17, l.art);
    for (let i = 0; i < 22; i++) dot(c, r() * 100, h * (0.28 + r() * 0.4), 0.4 + r() * 0.7, l.ink);
    c.fillStyle = l.more; c.beginPath(); c.ellipse(50, h * 1.02, 74, h * 0.24, 0, 0, 7); c.fill();
    for (let i = 0; i < 5; i++) {
      const x = 27 + i * 10 + r() * 4;
      const top = h * (0.62 - r() * 0.13 - (i === 2 ? 0.08 : 0));
      c.fillStyle = l.ink; c.fillRect(x, top, 8, h * 0.84 - top);
      shape(c, l.art, [x - 2, top], [x + 4, top - 13], [x + 10, top]);
      c.fillStyle = l.art; c.fillRect(x + 3, top + 7, 2, 4);
    }
  },
  pair: (c, h, l, r) => {
    const y = h * 0.62;
    c.globalAlpha = 0.9; dot(c, 36, y, 25, l.art); c.globalAlpha = 0.75; dot(c, 63, y + 3, 25, l.more); c.globalAlpha = 1;
    c.fillStyle = l.ink; c.save(); c.translate(50, y - 4); const s = 0.8 + r() * 0.5; c.scale(s, s);
    c.beginPath(); c.moveTo(0, 12); c.bezierCurveTo(-22, -4, -9, -17, 0, -6); c.bezierCurveTo(9, -17, 22, -4, 0, 12); c.fill(); c.restore();
    for (let i = 0; i < 9; i++) { c.save(); c.translate(r() * 100, h * (0.36 + r() * 0.6)); c.rotate(r() * 6); c.fillStyle = l.art; c.beginPath(); c.ellipse(0, 0, 3.4, 1.6, 0, 0, 7); c.fill(); c.restore(); }
  },
  planet: (c, h, l, r) => {
    for (let i = 0; i < 40; i++) dot(c, r() * 100, h * (0.25 + r() * 0.7), 0.3 + r() * 0.7, l.ink);
    const x = 30 + r() * 40;
    const y = h * 0.52;
    const s = 20 + r() * 10;
    dot(c, x, y, s, l.art);
    c.save(); c.beginPath(); c.arc(x, y, s, 0, 7); c.clip(); dot(c, x + s * 0.45, y + s * 0.3, s, l.more); c.restore();
    c.strokeStyle = l.ink; c.lineWidth = 2.2; c.beginPath(); c.ellipse(x, y, s * 1.65, s * 0.4, -0.35, -0.55, Math.PI + 0.5); c.stroke();
    c.strokeStyle = l.more; c.lineWidth = 0.7;
    for (let i = -8; i <= 8; i++) { c.beginPath(); c.moveTo(50 + i * 3, h * 0.8); c.lineTo(50 + i * 22, h); c.stroke(); }
    for (let i = 0; i < 6; i++) { const yy = h * 0.8 + i * i * 1.3; c.beginPath(); c.moveTo(0, yy); c.lineTo(100, yy); c.stroke(); }
  },
  lens: (c, h, l, r) => {
    const y = h * 0.6;
    [[36, l.more], [29, l.ink], [22, l.art], [13, l.ink], [5, l.box]].forEach(([s, color]) => dot(c, 50, y, s, color));
    dot(c, 42, y - 9, 3.4, l.box);
    c.fillStyle = l.ink; for (let i = 0; i < 12; i++) c.fillRect(i * 9 - 1, h * 0.93, 5, 4);
    if (r() < 0.5) { c.fillStyle = l.art; c.fillRect(6, h * 0.34, 3, 3); }
  },
  balloon: (c, h, l, r) => {
    const y = h * 0.52;
    for (let i = 0; i < 4; i++) { c.globalAlpha = 0.85; dot(c, 12 + r() * 76, h * (0.4 + r() * 0.35), 6 + r() * 6, "#fff"); }
    c.globalAlpha = 1;
    dot(c, 50, y, 23, l.more);
    c.fillStyle = l.art; c.beginPath(); c.ellipse(50, y, 9, 23, 0, 0, 7); c.fill();
    shape(c, l.more, [36, y + 18], [64, y + 18], [55, y + 32], [45, y + 32]);
    c.fillStyle = l.ink; c.beginPath(); c.roundRect(44, y + 36, 12, 9, 2); c.fill();
    c.fillStyle = l.ink; c.globalAlpha = 0.25; c.beginPath(); c.ellipse(50, h * 1.03, 80, h * 0.13, 0, 0, 7); c.fill(); c.globalAlpha = 1;
  },
  lamp: (c, h, l, r) => {
    const x = 34 + r() * 32;
    shape(c, l.art, [x, h * 0.4], [x - 38, h * 0.97], [x + 38, h * 0.97]);
    c.fillStyle = l.ink; c.fillRect(x - 1.4, h * 0.36, 2.8, h * 0.6); c.beginPath(); c.roundRect(x - 7, h * 0.34, 14, 9, 3); c.fill();
    someone(c, x + (r() < 0.5 ? -17 : 17), h * 0.95, 34, l.box);
    c.fillStyle = l.more; c.fillRect(0, h * 0.95, 100, h);
  },
  record: (c, h, l, r) => {
    const x = 50 + (r() - 0.5) * 40;
    const y = h * 0.64;
    dot(c, x, y, 40, l.art);
    c.strokeStyle = l.more; c.lineWidth = 0.5;
    for (let i = 17; i < 40; i += 3) { c.beginPath(); c.arc(x, y, i, 0, 7); c.stroke(); }
    dot(c, x, y, 13, l.more); dot(c, x, y, 2, l.box);
  },
  mesa: (c, h, l, r) => {
    dot(c, 50, h * 0.56, 24, l.art);
    c.fillStyle = l.more;
    const y = h * 0.78;
    for (const [x, w, tall] of [[4, 26, 24], [66, 30, 32 * (0.7 + r() * 0.5)]]) shape(c, l.more, [x - 6, y + 4], [x, y - tall], [x + w, y - tall], [x + w + 6, y + 4]);
    c.fillRect(0, y, 100, h);
    c.strokeStyle = l.ink; c.lineWidth = 5; c.lineCap = "round"; const x = 38 + r() * 20;
    c.beginPath(); c.moveTo(x, h); c.lineTo(x, h * 0.72); c.moveTo(x, h * 0.88); c.lineTo(x - 9, h * 0.88); c.lineTo(x - 9, h * 0.8); c.moveTo(x, h * 0.85); c.lineTo(x + 9, h * 0.85); c.lineTo(x + 9, h * 0.77); c.stroke();
  },
  columns: (c, h, l, r) => {
    c.fillStyle = l.art; c.fillRect(8, h * 0.4, 84, 6);
    shape(c, l.art, [6, h * 0.4], [50, h * 0.32], [94, h * 0.4]);
    for (let i = 0; i < 5; i++) { const x = 13 + i * 17; const broken = r() < 0.3; const top = broken ? h * (0.55 + r() * 0.15) : h * 0.43; c.fillStyle = l.art; c.fillRect(x, top, 8, h * 0.88 - top); c.fillStyle = l.more; c.fillRect(x + 5, top, 3, h * 0.88 - top); }
    c.fillStyle = l.more; c.fillRect(4, h * 0.88, 92, 5); c.fillStyle = l.ink; c.fillRect(0, h * 0.92, 100, h);
  },
  lights: (c, h, l, r) => {
    c.globalAlpha = 0.55;
    for (let i = 0; i < 4; i++) { const x = 10 + i * 27; const a = (r() - 0.5) * 60; shape(c, l.art, [x, h * 0.94], [x + a - 9, h * 0.25], [x + a + 9, h * 0.25]); }
    c.globalAlpha = 1; c.fillStyle = l.ink;
    for (let i = 0; i < 3; i++) { c.save(); c.translate(20 + i * 26 + r() * 8, h * (0.4 + r() * 0.16)); c.rotate(-0.15); c.fillRect(-7, -1, 14, 2.2); c.fillRect(-1, -7, 2.6, 14); c.fillRect(5, -3, 1.6, 6); c.restore(); }
    c.fillStyle = l.more; c.beginPath(); c.moveTo(0, h); for (let x = 0; x <= 100; x += 8) c.lineTo(x, h * 0.93 - r() * 8); c.lineTo(100, h); c.fill();
  },
};

const NAMES = Object.keys(PICTURES);
const draw = (c, h, l, name, take) => PICTURES[name](c, h, l, luck((NAMES.indexOf(name) * TAKES + take + 1) * 7919));
/** Which of the sheets below a film's picture is on. */
export const sheetOf = (film) => { const l = look(film); return NAMES.indexOf(l.picture) * TAKES + l.take; };
/** Every picture there is, `w` by `h`, in red, green and blue for a box's three colours. */
export const sheets = (w, h) => NAMES.flatMap((name) => Array.from({ length: TAKES }, (_, take) => {
  const c = document.createElement("canvas").getContext("2d", { alpha: false, willReadFrequently: true });
  c.canvas.width = w;
  c.canvas.height = h;
  c.fillStyle = "#000";
  c.fillRect(0, 0, w, h);
  c.scale(w / 100, w / 100);
  draw(c, (h / w) * 100, { box: "#000", art: "#f00", more: "#0f0", ink: "#00f" }, name, take);
  return c.getImageData(0, 0, w, h);
}));

const wrapped = (c, text, wide) => {
  const lines = [];
  let line = "";
  for (const word of text.split(" ")) {
    const with_ = line ? `${line} ${word}` : word;
    if (line && c.measureText(with_).width > wide) { lines.push(line); line = word; } else line = with_;
  }
  return [...lines, line];
};

/** The box's three sides that have something on them, unfolded: the back, the spine, the front. */
export const SLEEVE = { back: 510, spine: 131, high: 923 };
export const sleeve = (film) => {
  const { back: W, spine: T, high: H } = SLEEVE;
  const canvas = document.createElement("canvas");
  canvas.width = W * 2 + T;
  canvas.height = H;
  const c = canvas.getContext("2d");
  const l = look(film);
  const r = luck(film.id * 7 + 1);
  c.fillStyle = l.box;
  c.fillRect(0, 0, canvas.width, H);
  c.textBaseline = "alphabetic";

  // The front.
  c.save();
  c.translate(W + T, 0);
  c.beginPath(); c.rect(0, 0, W, H); c.clip();
  c.save(); c.scale(W / 100, W / 100); draw(c, (H / W) * 100, l, l.picture, l.take); c.restore();
  const text = lettered(film, l);
  let size = 118;
  let lines = [];
  for (; size > 26; size -= 4) {
    c.font = `${l.slant ? "italic " : ""}bold ${size}px ${l.font}`;
    lines = wrapped(c, text, W - 56);
    if (lines.length * size * 0.98 < H * 0.31 && lines.every((s) => c.measureText(s).width <= W - 56)) break;
  }
  c.textAlign = "center";
  c.fillStyle = l.ink;
  c.strokeStyle = l.box; c.lineJoin = "round"; c.lineWidth = size * 0.16;
  lines.forEach((s, i) => { const y = 46 + size * 0.8 + i * size * 0.98; c.strokeText(s, W / 2, y); c.fillText(s, W / 2, y); });
  const under = 46 + lines.length * size * 0.98 + 26;
  c.font = `600 22px ${CLEAN}`;
  const who = film.cast?.slice(0, 2).join("  ·  ");
  if (who) { c.lineWidth = 6; c.strokeText(who, W / 2, under, W - 50); c.fillText(who, W / 2, under, W - 50); }
  // Its rating, as a sticker somebody put on by hand.
  c.save();
  c.translate(W - 82, H - 96); c.rotate(-0.2 + r() * 0.4);
  c.beginPath();
  for (let i = 0; i < 32; i++) c.lineTo(Math.cos((i / 32) * Math.PI * 2) * (i % 2 ? 53 : 62), Math.sin((i / 32) * Math.PI * 2) * (i % 2 ? 53 : 62));
  c.fillStyle = film.average >= 7 ? "#ffd23f" : film.average >= 5 ? "#f4f1e6" : "#ff8a70";
  c.fill();
  c.fillStyle = "#1b1712"; c.font = `bold 46px ${TALL}`; c.fillText(film.average ? film.average.toFixed(1) : "?", 0, 18);
  c.restore();
  // Years of being taken down and put back.
  c.globalAlpha = 0.18; c.strokeStyle = "#fff"; c.lineWidth = 1.5;
  for (let i = 0; i < 9; i++) { const x = r() * W; const y = r() * H; c.beginPath(); c.moveTo(x, y); c.lineTo(x + (r() - 0.5) * 60, y + (r() - 0.5) * 120); c.stroke(); }
  c.fillStyle = "#fff"; c.fillRect(0, 0, 3, H); c.fillRect(0, H - 3, W, 3);
  c.restore();

  // The spine.
  c.save();
  c.translate(W, 0);
  c.fillStyle = l.art; c.fillRect(0, 0, T, 66); c.fillRect(0, H - 128, T, 128);
  c.fillStyle = l.box; c.textAlign = "center"; c.font = `bold 34px ${TALL}`; c.fillText(film.year || "?", T / 2, 46);
  c.save(); c.beginPath(); c.rect(8, H - 120, T - 16, 112); c.clip(); c.translate(-4, H - 176); c.scale(1.4, 1.4); draw(c, 128, { ...l, box: l.art, art: l.box }, l.picture, l.take); c.restore();
  c.translate(T, 80); c.rotate(Math.PI / 2);
  c.fillStyle = l.ink; c.textBaseline = "middle"; c.textAlign = "center";
  spine(c, film, 0, 0, H - 222, T);
  c.restore();

  // The back: what is known, and nothing that isn't.
  c.save();
  c.fillStyle = l.ink; c.textAlign = "left"; c.textBaseline = "alphabetic";
  let y = 74;
  c.font = `bold 38px ${l.font}`;
  for (const s of wrapped(c, film.title, W - 80).slice(0, 3)) { c.fillText(s, 40, y, W - 80); y += 42; }
  c.font = `500 21px ${CLEAN}`;
  const facts = [[film.year ? `${film.year}` : "", film.genres.split("|").join(", ")].filter(Boolean).join("  ·  "), film.director && `Directed by ${film.director}`, film.cast?.length && `With ${film.cast.join(", ")}`];
  for (const s of facts.filter(Boolean).flatMap((s) => wrapped(c, s, W - 80))) { c.fillText(s, 40, y, W - 80); y += 28; }
  y += 14;
  c.fillStyle = l.art; c.fillRect(40, y, W - 80, 4); y += 44;
  if (film.about?.length) {
    c.fillStyle = l.ink; c.font = `italic 24px ${OLD}`;
    const about = `Contains: ${film.about.slice(0, 14).join(", ")}.`;
    for (const s of wrapped(c, about, W - 80).slice(0, 9)) { c.fillText(s, 40, y); y += 32; }
  }
  // Its number is TMDB's, and the bars are the number.
  c.fillStyle = "#f6f2e6"; c.fillRect(40, H - 168, 230, 128);
  c.fillStyle = "#15120e";
  let x = 56;
  for (const bit of film.id.toString(2).padStart(20, "0").repeat(2)) { const w = bit === "1" ? 4 : 2; if (x < 252) c.fillRect(x, H - 156, w, 78); x += w + 2.4; }
  c.font = `22px ${TYPED}`; c.fillText(String(film.id), 58, H - 52);
  c.fillStyle = l.ink; c.font = `bold 23px ${TALL}`; c.textAlign = "right";
  c.fillText("BE KIND.", W - 40, H - 76); c.fillText("REWIND.", W - 40, H - 48);
  c.restore();
  return canvas;
};
