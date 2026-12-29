// The shop: a round room with every film on its wall, and you in the middle. It is drawn
// with WebGL and nothing else, and all of its tapes in one go. Lengths are in metres.

import { look, sheetOf, sheets as pictures, sleeve, spine, SLEEVE } from "/tape.js";

const TAU = Math.PI * 2;
const [THICK, HIGH, DEEP] = [0.027, 0.19, 0.105];
const REACH = (Math.hypot(THICK, HIGH, DEEP) / 2) * 1.2; // from a tape's middle to its corner, and a little
const RADIUS = 1.95;
const ROWS = 12;
const ROW = 0.222;
const FLOOR_GAP = 0.16;
const TOP = FLOOR_GAP + ROWS * ROW;
const EYE = 1.52;
const FOV = (57 * Math.PI) / 180;

// Where a tape is: on its shelf, loose, or with you, in one of three places.
const [HOME, LOOSE, HELD, TABLE, PILE] = [0, 1, 2, 3, 4];

// Titles are written small on ten sheets, 512 to a sheet.
const [CELL_W, CELL_H, SHEET] = [256, 32, 2048];
const PER_SHEET = (SHEET / CELL_W) * (SHEET / CELL_H);

// Letters five dots by seven, from the space to Z: five columns each, the top dot first.
const DOTS = `0000000000 00005f0000 0007000700 147f147f14 242a7f2a12 2313086462 3649552250 0005030000 001c224100 0041221c00
  14083e0814 08083e0808 0050300000 0808080808 0060600000 2010080402 3e5149453e 00427f4000 4261514946 2141454b31 1814127f10
  2745454539 3c4a494930 0171090503 3649494936 064949291e 0036360000 0056360000 0814224100 1414141414 0041221408 0201510906
  324979413e 7e1111117e 7f49494936 3e41414122 7f4141221c 7f49494941 7f09090901 3e4149497a 7f0808087f 00417f4100 2040413f01
  7f08142241 7f40404040 7f020c027f 7f0408107f 3e4141413e 7f09090906 3e4151215e 7f09192946 4649494931 01017f0101 3f4040403f
  1f2040201f 3f4038403f 6314081463 0708700807 6151494543`.split(/\s+/);
const DOT = 3; // tapes wide

const clamp = (x, a, b) => Math.min(b, Math.max(a, x));
const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));

// Turns, as quaternions: [x, y, z, w].
const mul = ([ax, ay, az, aw], [bx, by, bz, bw]) => [
  aw * bx + ax * bw + ay * bz - az * by,
  aw * by - ax * bz + ay * bw + az * bx,
  aw * bz + ax * by - ay * bx + az * bw,
  aw * bw - ax * bx - ay * by - az * bz,
];
const rx = (a) => [Math.sin(a / 2), 0, 0, Math.cos(a / 2)];
const ry = (a) => [0, Math.sin(a / 2), 0, Math.cos(a / 2)];
const rz = (a) => [0, 0, Math.sin(a / 2), Math.cos(a / 2)];

const LIGHT = `
uniform float uOn, uDim, uSelf;
uniform vec3 uCam, uTorch;
vec3 lit(vec3 base, vec3 n, vec3 p, float shade) {
  vec3 l = vec3(0., 3.05, 0.) - p;
  float d = length(l);
  l /= d;
  vec3 r = p - uCam;
  float far = length(r);
  r /= far;
  float key = max(dot(n, l), 0.) * 1.5 / (.7 + .22 * d * d);
  float fill = .42 + .12 * n.y + .24 * max(dot(n, -r), 0.);
  vec3 c = base * (key * vec3(1., .96, .86) + fill * vec3(.86, .92, .96)) * shade * uOn;
  float cone = smoothstep(.945, .99, dot(r, uTorch)) * (1. + .25 * smoothstep(.995, .999, dot(r, uTorch)));
  c += base * cone * (.25 + .75 * max(dot(n, -r), 0.)) * vec3(1.3, 1.13, .82) * 1.5 / (.7 + .2 * far * far) * (1. - uOn) * mix(shade, 1., .3);
  c += base * vec3(.02, .035, .05) * (1. - uOn);
  c = mix(c, c * .34, uDim);
  return mix(c, base * (.62 + .42 * max(dot(n, normalize(-r + vec3(-.25, .5, 0.))), 0.)), uSelf);
}`;

const TAPE_VERTEX = `#version 300 es
layout(location=0) in vec3 aV;
layout(location=1) in vec3 aN;
layout(location=2) in vec3 iAt;
layout(location=3) in vec4 iTurn;
layout(location=4) in vec2 iGlow;
layout(location=5) in float iId;
layout(location=6) in vec4 iBox;
layout(location=7) in vec3 iInk;
layout(location=8) in vec3 iArt;
uniform mat4 uSee;
out vec3 vV, vP, vN, vBox, vInk, vArt;
flat out vec3 vFace;
flat out float vId, vSheet;
out float vGlow;
vec3 turn(vec4 q, vec3 v) { return v + 2. * cross(q.xyz, cross(q.xyz, v) + q.w * v); }
void main() {
  vec3 size = vec3(${THICK}, ${HIGH}, ${DEEP}) * iGlow.y;
  vec3 p = iAt + turn(iTurn, aV * size);
  vV = aV; vP = p; vFace = aN; vN = turn(iTurn, aN);
  vBox = iBox.rgb; vSheet = iBox.a * 255.; vInk = iInk; vArt = iArt; vGlow = iGlow.x; vId = iId;
  gl_Position = uSee * vec4(p, 1.);
}`;

const TAPE_PIXEL = `#version 300 es
precision highp float;
precision highp sampler2DArray;
in vec3 vV, vP, vN, vBox, vInk, vArt;
flat in vec3 vFace;
flat in float vId, vSheet;
in float vGlow;
uniform sampler2DArray uTitles, uPictures;
uniform sampler2D uSleeve;
uniform float uHero, uFind, uWrite;
out vec4 color;
${LIGHT}
float title(float along, float down) {
  float i = floor(vId + .5);
  vec2 cell = vec2(mod(i, 8.), mod(floor(i / 8.), 64.));
  return texture(uTitles, vec3((cell.x + along) / 8., (cell.y + down) / 64., floor(i / ${PER_SHEET}.))).r;
}
void main() {
  vec3 base = vec3(.055, .05, .06);
  float down = .5 - vV.y;
  if (uHero > .5) {
    float all = ${(SLEEVE.back * 2 + SLEEVE.spine).toFixed(1)};
    if (vFace.z > .5) base = texture(uSleeve, vec2((${SLEEVE.back}. + (vV.x + .5) * ${SLEEVE.spine}.) / all, down)).rgb;
    else if (vFace.x > .5) base = texture(uSleeve, vec2((${SLEEVE.back + SLEEVE.spine}. + (.5 - vV.z) * ${SLEEVE.back}.) / all, down)).rgb;
    else if (vFace.x < -.5) base = texture(uSleeve, vec2((vV.z + .5) * ${SLEEVE.back}. / all, down)).rgb;
  } else if (vFace.z > .5) {
    float across = vV.x + .5;
    base = vBox;
    base = mix(base, vArt, step(down, .075) + step(.885, down));
    float along = (down - .095) / .77;
    if (along > 0. && along < 1.) base = mix(base, vInk, title(along, 1. - across));
    base *= .84 + .16 * smoothstep(0., .1, across) * smoothstep(1., .9, across);
  } else if (abs(vFace.x) > .5) {
    float across = vFace.x > 0. ? .5 - vV.z : vV.z + .5;
    vec3 of = texture(uPictures, vec3(across, down, floor(vSheet + .5))).rgb;
    of /= max(1., of.r + of.g + of.b);
    base = vBox * (1. - of.r - of.g - of.b) + vArt * of.r + mix(vArt, vInk, .4) * of.g + vInk * of.b;
    // Its title goes across the top, as large as one line lets it.
    float line = (down - .06) / .13;
    float along = (across - .04) / .92;
    base = mix(base, vBox, step(abs(line - .5), .62));
    if (line > 0. && line < 1. && along > 0. && along < 1.) base = mix(base, vInk, title(along, line));
  }
  float r = length(vP.xz);
  float inside = smoothstep(${RADIUS - 0.03}, ${RADIUS + 0.1}, r);
  float shade = mix(1., .3, inside) * (1. - .45 * smoothstep(.3, .5, vV.y) * step(${RADIUS - 0.02}, r) * step(.5, abs(vFace.z)));
  vec3 c = lit(base, normalize(vN), vP, shade);
  c = mix(c, c * .22, uFind * (1. - clamp(vGlow, 0., 1.)));
  c += (base * .55 + vec3(.24, .16, .03)) * clamp(vGlow, 0., 1.) * .8;
  // Part of a letter or a picture, a tape is light before it is itself.
  c = mix(c, vec3(1., .92, .68), clamp(vGlow, 0., 1.) * uWrite * .8);
  color = vec4(c, 1.);
}`;

const PICK_PIXEL = `#version 300 es
precision highp float;
in vec3 vV, vP, vN, vBox, vInk, vArt;
flat in vec3 vFace;
flat in float vId, vSheet;
in float vGlow;
out vec4 color;
void main() {
  float i = floor(vId + 1.5);
  color = vec4(mod(i, 256.), mod(floor(i / 256.), 256.), 0., 255.) / 255.;
}`;

const ROOM_VERTEX = `#version 300 es
layout(location=0) in vec3 aP;
layout(location=1) in vec3 aN;
layout(location=2) in vec3 aU;
uniform mat4 uSee;
out vec3 vP, vN, vU;
void main() { vP = aP; vN = aN; vU = aU; gl_Position = uSee * vec4(aP, 1.); }`;

const ROOM_PIXEL = `#version 300 es
precision highp float;
in vec3 vP, vN, vU;
uniform sampler2D uSigns, uCarpet;
out vec4 color;
${LIGHT}
void main() {
  vec3 base;
  float shade = 1.;
  float own = 0.;
  int kind = int(vU.z + .5);
  if (kind == 0) { base = vec3(.80, .69, .50); shade = mix(1., .3, smoothstep(${RADIUS}, ${RADIUS + 0.09}, length(vP.xz))); }
  else if (kind == 1) { base = vec3(.16, .13, .13); shade = .4; }
  else if (kind == 2) { base = texture(uSigns, vU.xy).rgb; own = .5; }
  else if (kind == 3) { base = texture(uCarpet, vU.xy).rgb; shade = mix(1.05, .35, smoothstep(1.2, ${(RADIUS + 0.05).toFixed(3)}, length(vP.xz))); }
  else if (kind == 4) {
    vec2 g = abs(fract(vP.xz / .45) - .5);
    base = mix(vec3(.80, .79, .74), vec3(.5, .49, .46), step(.485, max(g.x, g.y)));
    shade = .75;
  }
  else if (kind == 5) { color = vec4(mix(vec3(.10, .11, .12), vec3(1., .99, .93), uOn) * mix(1., .5, uDim), 1.); return; }
  else { base = vec3(.80, .20, .12); }
  vec3 c = lit(base, normalize(vN), vP, shade) + base * own * uOn * mix(1., .34, uDim) * .5;
  color = vec4(c, 1.);
}`;

const program = (gl, vertex, pixel) => {
  const p = gl.createProgram();
  for (const [kind, text] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, pixel]]) {
    const s = gl.createShader(kind);
    gl.shaderSource(s, text);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
    gl.attachShader(p, s);
  }
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
  const at = {};
  for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) {
    const { name } = gl.getActiveUniform(p, i);
    at[name] = gl.getUniformLocation(p, name);
  }
  return { p, at };
};

// The walls, the shelves, the floor and the ceiling, as triangles.
const building = () => {
  const out = [];
  const N = 180;
  const quad = (a, b, c, d) => { for (const v of [a, b, c, a, c, d]) out.push(...v); };
  const ring = (r1, y1, r2, y2, normal, kind, uv = () => [0, 0]) => {
    for (let i = 0; i < N; i++) {
      const [a, b] = [(i / N) * TAU, ((i + 1) / N) * TAU];
      const v = (t, r, y, low) => [Math.sin(t) * r, y, -Math.cos(t) * r, ...normal(t), ...uv(t, r, low), kind];
      quad(v(a, r1, y1, 0), v(b, r1, y1, 0), v(b, r2, y2, 1), v(a, r2, y2, 1));
    }
  };
  const inward = (t) => [-Math.sin(t), 0, Math.cos(t)];
  const [up, down] = [() => [0, 1, 0], () => [0, -1, 0]];
  const back = RADIUS + DEEP + 0.004;
  ring(back, 0, back, TOP + 0.02, inward, 1);
  for (let k = 0; k <= ROWS; k++) {
    const y = FLOOR_GAP + k * ROW;
    ring(RADIUS - 0.006, y - 0.016, RADIUS - 0.006, y, inward, 0);
    ring(RADIUS - 0.006, y, back, y, up, 0);
    ring(RADIUS - 0.006, y - 0.016, back, y - 0.016, down, 0);
  }
  ring(RADIUS - 0.01, 0, RADIUS - 0.01, FLOOR_GAP - 0.016, inward, 6);
  ring(RADIUS - 0.03, TOP + 0.03, RADIUS - 0.03, TOP + 0.25, inward, 2, (t, _, low) => [t / TAU, 1 - low]);
  ring(RADIUS - 0.03, TOP + 0.03, back, TOP + 0.03, down, 6);
  ring(0, 0, back, 0, up, 3, (t, r) => [(Math.sin(t) * r) / 1.7, (-Math.cos(t) * r) / 1.7]);
  ring(0, TOP + 0.36, back, TOP + 0.36, down, 4);
  ring(0.62, TOP + 0.33, 0.78, TOP + 0.33, down, 5);
  ring(0.6, TOP + 0.35, 0.62, TOP + 0.33, down, 6);
  ring(0.78, TOP + 0.33, 0.8, TOP + 0.35, down, 6);
  return new Float32Array(out);
};

// The sort of carpet that hides everything.
const carpet = () => {
  const c = document.createElement("canvas").getContext("2d");
  c.canvas.width = c.canvas.height = 1024;
  c.fillStyle = "#123f45";
  c.fillRect(0, 0, 1024, 1024);
  const colors = ["#f25c3b", "#ffc52e", "#f3ead2", "#2fb8a6", "#e77aa8"];
  c.lineCap = c.lineJoin = "round";
  for (let i = 0; i < 95; i++) {
    const [x, y, a] = [Math.random() * 1024, Math.random() * 1024, Math.random() * TAU];
    const color = colors[i % 5];
    // Whatever goes over an edge comes in at the other.
    for (const dx of [-1024, 0, 1024]) for (const dy of [-1024, 0, 1024]) {
      if (x + dx < -90 || x + dx > 1114 || y + dy < -90 || y + dy > 1114) continue;
      c.save();
      c.translate(x + dx, y + dy);
      c.rotate(a);
      c.fillStyle = c.strokeStyle = color;
      c.lineWidth = 9;
      c.beginPath();
      if (i % 4 === 0) { c.moveTo(-44, 0); for (let k = 0; k < 6; k++) c.lineTo(-30 + k * 15, k % 2 ? -14 : 14); c.stroke(); }
      else if (i % 4 === 1) { c.moveTo(0, -24); c.lineTo(23, 17); c.lineTo(-23, 17); c.closePath(); c.fill(); }
      else if (i % 4 === 2) { c.arc(0, 0, 21, 0, Math.PI); c.fill(); }
      else { c.moveTo(-40, 0); c.bezierCurveTo(-20, -40, 20, 40, 40, 0); c.stroke(); }
      c.restore();
    }
  }
  c.globalAlpha = 0.09;
  for (let i = 0; i < 9000; i++) { c.fillStyle = i % 2 ? "#000" : "#fff"; c.fillRect(Math.random() * 1024, Math.random() * 1024, 3, 3); }
  return c.canvas;
};

const surname = (name) => name.split(" ").at(-1) || "";
const hue = (hex) => {
  const [r, g, b] = rgb(hex).map((x) => x / 255);
  const [hi, lo] = [Math.max(r, g, b), Math.min(r, g, b)];
  if (hi - lo < 0.09) return 7 + hi;
  const h = hi === r ? ((g - b) / (hi - lo) + 6) % 6 : hi === g ? (b - r) / (hi - lo) + 2 : (r - g) / (hi - lo) + 4;
  return h;
};
// How the shop can be put in order: which section a film is in, and its place there.
const ORDERS = {
  kind: { of: (f) => f.genres.split("|")[0] || "Who knows", by: (a, b) => a.title.localeCompare(b.title), sections: (names, n) => names.sort((a, b) => n.get(b) - n.get(a)) },
  year: { of: (f) => (f.year ? `${Math.floor(f.year / 10) * 10}s` : "Undated"), by: (a, b) => a.year - b.year || a.title.localeCompare(b.title), sections: (names) => names.sort() },
  rating: { of: (f) => (f.average >= 8 ? "8 and up" : f.average >= 1 ? `${Math.floor(f.average)} and a bit` : "Nobody voted"), by: (a, b) => b.average - a.average, sections: (names) => names.sort((a, b) => (parseInt(b) || -1) - (parseInt(a) || -1)) },
  director: { of: (f) => surname(f.director)[0]?.normalize("NFD")[0].toUpperCase() ?? "?", by: (a, b) => surname(a.director).localeCompare(surname(b.director)) || a.director.localeCompare(b.director) || a.year - b.year, sections: (names) => names.sort() },
  color: { of: () => "By the colour of the box", by: (a, b) => look(a).hue - look(b).hue, sections: (names) => names },
};

export const makeRoom = (canvas, films, on) => {
  // Where there is no graphics card the same picture is drawn by the processor, and has to be
  // a plainer one.
  const probe = document.createElement("canvas").getContext("webgl2", { failIfMajorPerformanceCaveat: true });
  const says = (what) => `${probe.getParameter(what)}`;
  const named = probe && (says(probe.RENDERER) !== "WebKit WebGL" ? says(probe.RENDERER) : says(probe.getExtension("WEBGL_debug_renderer_info")?.UNMASKED_RENDERER_WEBGL ?? probe.RENDERER));
  const strong = probe !== null && !/swiftshader|llvmpipe|softpipe|software|basic render/i.test(named);
  probe?.getExtension("WEBGL_lose_context")?.loseContext();
  const gl = canvas.getContext("webgl2", { antialias: strong, alpha: false, powerPreference: "high-performance" });
  if (!gl) throw new Error("this browser has no WebGL2");
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const n = films.length;
  const at = new Map(films.map((f, i) => [f.id, i]));
  for (const f of films) look(f).hue = hue(look(f).box);

  // ---- What is where. ----
  const live = new Float32Array(n * 9); // place 3, turn 4, glow, size
  const v = new Float32Array(n * 3);
  const w = new Float32Array(n * 3);
  const home = new Float32Array(n * 6); // place 3, turn y w, angle
  const slot = new Int32Array(n);
  const mode = new Uint8Array(n);
  const out = new Float32Array(n);
  const wait = new Float32Array(n).fill(1e9);
  const rest = new Float32Array(n * 5); // lying down: height, turn 4
  const down = new Uint8Array(n);
  const lit = new Uint8Array(n);
  const gone = new Uint8Array(n);
  let columns = 420;
  let pitch = TAU / columns;
  let now = 0;
  let busy = 6;
  let hovered = -1;
  let dim = 0;
  let find = 0;
  let finding = false;
  let power = 1;
  let lights = 1;
  let shake = 0;

  const cam = { yaw: 0, pitch: 0.06, back: 1.15, yawV: still ? 0 : 0.5, to: null, backTo: 0.8, pitchTo: null, x: 0, y: EYE, z: 0, q: [0, 0, 0, 1] };
  // The part of the page nothing is in front of: how far down it starts and ends, from 0 to 1.
  let band = [0.08, 0.8, 0.85];
  const pointer = { x: 0, y: 0, moved: false, on: false };

  // ---- Tapes that are with you, each with its own picture. ----
  const heroes = new Map(); // place in `films` → { mode, k, texture, turn }
  let table = [];
  let pile = [];
  let held = -1;
  const spin = { x: 0, y: 0, vy: 0, goal: 0 }; // `goal` is the side it comes to rest on

  // ---- The graphics card's side. Colours go to it in fours, which every driver takes. ----
  canvas.addEventListener("webglcontextlost", () => on.lost?.());
  const tapes = program(gl, TAPE_VERTEX, TAPE_PIXEL);
  const picks = program(gl, TAPE_VERTEX, PICK_PIXEL);
  const walls = program(gl, ROOM_VERTEX, ROOM_PIXEL);
  const buffer = (data, usage) => { const b = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, b); gl.bufferData(gl.ARRAY_BUFFER, data, usage); return b; };
  const attributes = (b, list, stride, each) => {
    gl.bindBuffer(gl.ARRAY_BUFFER, b);
    for (const [where, size, offset, type = gl.FLOAT, normal = false] of list) {
      gl.enableVertexAttribArray(where);
      gl.vertexAttribPointer(where, size, type, normal, stride, offset);
      gl.vertexAttribDivisor(where, each);
    }
  };
  const cube = (() => {
    const o = [];
    for (const [a, b, c] of [[0, 1, 2], [1, 2, 0], [2, 0, 1]]) for (const s of [-1, 1]) {
      const corner = (p, q) => { const t = [0, 0, 0]; t[a] = s / 2; t[b] = p / 2; t[c] = q / 2; const m = [0, 0, 0]; m[a] = s; return [...t, ...m]; };
      const f = [corner(-1, -1), corner(1, -1), corner(1, 1), corner(-1, 1)];
      for (const i of s > 0 ? [0, 1, 2, 0, 2, 3] : [0, 2, 1, 0, 3, 2]) o.push(...f[i]);
    }
    return buffer(new Float32Array(o), gl.STATIC_DRAW);
  })();
  const painted = (list) => {
    const d = new DataView(new ArrayBuffer(list.length * 16));
    list.forEach((i, k) => {
      const l = look(films[i]);
      d.setFloat32(k * 16, i, true);
      d.setUint8(k * 16 + 7, sheetOf(films[i]));
      [l.box, l.ink, l.art].forEach((color, j) => rgb(color).forEach((x, m) => d.setUint8(k * 16 + 4 + j * 4 + m, x)));
    });
    return d.buffer;
  };
  const array = (moving, fixed) => {
    const a = gl.createVertexArray();
    gl.bindVertexArray(a);
    attributes(cube, [[0, 3, 0], [1, 3, 12]], 24, 0);
    attributes(moving, [[2, 3, 0], [3, 4, 12], [4, 2, 28]], 36, 1);
    attributes(fixed, [[5, 1, 0], [6, 4, 4, gl.UNSIGNED_BYTE, true], [7, 4, 8, gl.UNSIGNED_BYTE, true], [8, 4, 12, gl.UNSIGNED_BYTE, true]], 16, 1);
    return a;
  };
  // Only the tapes in view are sent, about a quarter of them: each costs the card something,
  // seen or not.
  const paint = new Uint32Array(painted(films.map((_, i) => i)));
  const [sentLive, sentPaint] = [new Float32Array(n * 9), new Uint32Array(n * 4)];
  let sent = 0;
  const moving = buffer(sentLive, gl.DYNAMIC_DRAW);
  const fixed = buffer(sentPaint, gl.DYNAMIC_DRAW);
  const all = array(moving, fixed);
  const oneMoving = buffer(new Float32Array(9), gl.DYNAMIC_DRAW);
  const oneFixed = buffer(new ArrayBuffer(16), gl.DYNAMIC_DRAW);
  const one = array(oneMoving, oneFixed);
  const built = building();
  const room = gl.createVertexArray();
  gl.bindVertexArray(room);
  attributes(buffer(built, gl.STATIC_DRAW), [[0, 3, 0], [1, 3, 12], [2, 3, 24]], 36, 0);
  gl.bindVertexArray(null);

  const sharp = strong ? gl.getExtension("EXT_texture_filter_anisotropic") : null;
  const picture = (source, repeat, old) => {
    const t = old ?? gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, source);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    for (const s of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, s, repeat ? gl.REPEAT : gl.CLAMP_TO_EDGE);
    if (sharp) gl.texParameterf(gl.TEXTURE_2D, sharp.TEXTURE_MAX_ANISOTROPY_EXT, 8);
    return t;
  };
  const rug = picture(carpet(), true);
  const signs = document.createElement("canvas").getContext("2d");
  signs.canvas.width = Math.min(8192, gl.getParameter(gl.MAX_TEXTURE_SIZE));
  signs.canvas.height = 128;
  let signTexture = null;

  const sheets = Math.ceil(n / PER_SHEET);
  const titles = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D_ARRAY, titles);
  gl.texStorage3D(gl.TEXTURE_2D_ARRAY, 8, gl.R8, SHEET, SHEET, sheets);
  // Its smaller sizes are made once, when the last sheet is written.
  gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  if (sharp) gl.texParameterf(gl.TEXTURE_2D_ARRAY, sharp.TEXTURE_MAX_ANISOTROPY_EXT, 8);
  const covers = gl.createTexture();
  {
    const [w_, h_, list] = [128, 232, pictures(128, 232)];
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, covers);
    gl.texStorage3D(gl.TEXTURE_2D_ARRAY, 7, gl.RGBA8, w_, h_, list.length);
    list.forEach((d, i) => gl.texSubImage3D(gl.TEXTURE_2D_ARRAY, 0, 0, 0, i, w_, h_, 1, gl.RGBA, gl.UNSIGNED_BYTE, d));
    gl.generateMipmap(gl.TEXTURE_2D_ARRAY);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    for (const s of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D_ARRAY, s, gl.CLAMP_TO_EDGE);
    if (sharp) gl.texParameterf(gl.TEXTURE_2D_ARRAY, sharp.TEXTURE_MAX_ANISOTROPY_EXT, 4);
  }
  const pickAt = gl.createFramebuffer();
  gl.bindFramebuffer(gl.FRAMEBUFFER, pickAt);
  for (const [where, format] of [[gl.COLOR_ATTACHMENT0, gl.RGBA8], [gl.DEPTH_ATTACHMENT, gl.DEPTH_COMPONENT16]]) {
    const b = gl.createRenderbuffer();
    gl.bindRenderbuffer(gl.RENDERBUFFER, b);
    gl.renderbufferStorage(gl.RENDERBUFFER, format, 1, 1);
    gl.framebufferRenderbuffer(gl.FRAMEBUFFER, where, gl.RENDERBUFFER, b);
  }
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);

  // ---- Putting the shop in order. ----
  let order = "kind";
  const arrange = (kind, gently = false) => {
    order = kind;
    for (let i = 0; i < n; i++) if (mode[i] === LOOSE) { mode[i] = HOME; v.fill(0, i * 3, i * 3 + 3); }
    const { of, by, sections } = ORDERS[kind];
    const groups = new Map();
    films.forEach((f, i) => { const s = of(f); (groups.get(s) ?? groups.set(s, []).get(s)).push(i); });
    const names = sections([...groups.keys()], new Map([...groups].map(([k, l]) => [k, l.length])));
    columns = names.reduce((sum, s) => sum + Math.ceil(groups.get(s).length / ROWS) + 1, 0);
    pitch = TAU / columns;
    let column = 0;
    const c = signs;
    const { width, height } = c.canvas;
    c.fillStyle = "#c93a22";
    c.fillRect(0, 0, width, height);
    c.fillStyle = "#ffc52e";
    c.fillRect(0, 0, width, 5);
    c.fillRect(0, height - 5, width, 5);
    c.textAlign = "center";
    c.textBaseline = "middle";
    for (const s of names) {
      const list = groups.get(s).sort((a, b) => by(films[a], films[b]));
      const wide = Math.ceil(list.length / ROWS);
      list.forEach((i, k) => {
        const [col, row] = [column + Math.floor(k / ROWS), ROWS - 1 - (k % ROWS)];
        const a = (col + 0.5) * pitch;
        const r = RADIUS + DEEP / 2;
        home.set([Math.sin(a) * r, FLOOR_GAP + row * ROW + HIGH / 2, -Math.cos(a) * r, Math.sin(-a / 2), Math.cos(-a / 2), a], i * 6);
        slot[i] = col * ROWS + (ROWS - 1 - row);
        if (!gently) wait[i] = now + (still ? 0 : (k / list.length) * 0.5 + Math.random() * 0.9);
      });
      const [from, to] = [(column / columns) * width, ((column + wide) / columns) * width];
      const text = s.toUpperCase();
      c.fillStyle = "#fff4d8";
      // A section too small for its name goes without.
      for (let size = 74; size >= 30; size -= 4) {
        c.font = `${size}px Impact, "Haettenschweiler", "Arial Narrow Bold", sans-serif`;
        const one = c.measureText(text).width;
        if (one > to - from - 6) continue;
        const times = Math.max(1, Math.floor((to - from) / Math.max(one + 260, 900)));
        for (let k = 0; k < times; k++) c.fillText(text, from + ((k + 0.5) / times) * (to - from), height / 2 + 4);
        break;
      }
      c.fillStyle = "#ffc52e";
      c.fillRect(to + (0.5 / columns) * width - 3, 0, 6, height);
      column += wide + 1;
    }
    signTexture = picture(c.canvas, true, signTexture);
    busy = now + 5;
  };

  // ---- What the wall shows: any picture twelve shelves high, made by pulling tapes out. ----
  const wall = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  wall.canvas.height = ROWS;
  let bits = null;
  let bitsFrom = 0;
  let saying = null;
  let horse = 0;
  let gallop = 0;
  const running = (c, p) => {
    // A horse, in the manner of Mr Muybridge's: four legs, each a quarter of a stride apart.
    c.save();
    c.scale(1, 10 / 96);
    c.strokeStyle = c.fillStyle = "#fff";
    c.lineCap = c.lineJoin = "round";
    const bob = Math.sin(p * 2) * 3;
    c.beginPath(); c.ellipse(48, 42 + bob, 28, 16, -0.05, 0, TAU); c.fill();
    c.lineWidth = 13; c.beginPath(); c.moveTo(68, 38 + bob); c.lineTo(81, 16 + bob * 1.6); c.stroke();
    c.lineWidth = 9; c.beginPath(); c.moveTo(81, 14 + bob * 1.6); c.lineTo(94, 24 + bob * 1.6); c.stroke();
    c.lineWidth = 5; c.beginPath(); c.moveTo(22, 36 + bob); c.quadraticCurveTo(8, 32 + bob, 2, 44 + Math.sin(p) * 8); c.stroke();
    for (const [x, off] of [[66, 0], [62, 0.9], [30, 2.9], [34, 3.7]]) {
      const a = Math.sin(p + off) * 0.95;
      const bend = Math.max(0, Math.cos(p + off)) * 1.25;
      const [kx, ky] = [x + Math.sin(a) * 20, 48 + bob + Math.cos(a) * 20];
      c.lineWidth = 8; c.beginPath(); c.moveTo(x, 46 + bob); c.lineTo(kx, ky);
      c.lineTo(kx + Math.sin(a - bend) * 23, ky + Math.cos(a - bend) * 23); c.stroke();
    }
    c.restore();
  };
  const paintWall = (dt) => {
    bits = null;
    if (horse > 0) {
      gallop += dt * clamp(Math.abs(cam.yawV) * 2.2, 5, 13);
      const wide = Math.round(1.3 / pitch);
      wall.canvas.width = wide;
      wall.save();
      wall.scale(wide / 96, 1);
      if (cam.yawV < 0) { wall.translate(96, 0); wall.scale(-1, 1); }
      running(wall, gallop);
      wall.restore();
      bits = wall.getImageData(0, 0, wide, ROWS);
      bitsFrom = Math.round(cam.yaw / pitch - wide / 2);
    } else if (saying) {
      // It comes in from the right, and goes out at the left.
      saying.x -= dt * 42;
      if (saying.x < -saying.text.length * 6 * DOT) { saying = null; busy = Math.max(busy, now + 1.5); return; }
      bits = saying;
      bitsFrom = Math.round(cam.yaw / pitch - 65 + saying.x);
    }
  };
  const shown = (s) => {
    if (!bits) return 0;
    const col = (((Math.floor(s / ROWS) - bitsFrom) % columns) + columns) % columns;
    if (bits === saying) {
      const dot = Math.floor(col / DOT);
      const letter = DOTS[saying.text.charCodeAt(Math.floor(dot / 6)) - 32];
      const row = (s % ROWS) - 1;
      return letter && dot % 6 < 5 && row >= 0 && row < 7 ? (parseInt(letter.slice((dot % 6) * 2, (dot % 6) * 2 + 2), 16) >> row) & 1 : 0;
    }
    return col < bits.width ? bits.data[(col + (s % ROWS) * bits.width) * 4 + 3] / 255 : 0;
  };

  // ---- Everything on the floor. ----
  const G = 64;
  const heap = new Float32Array(G * G);
  const cell = (x, z) => clamp(Math.floor((z / 4.2 + 0.5) * G), 0, G - 1) * G + clamp(Math.floor((x / 4.2 + 0.5) * G), 0, G - 1);
  const height = (x, z) => { const c = cell(x, z); return Math.max(heap[c], (heap[c - 1] + heap[c + 1] + heap[c - G] + heap[c + G]) / 4 || 0); };
  let fallen = false;
  const quake = () => {
    fallen = true;
    heap.fill(0);
    shake = still ? 0 : 1;
    saying = null;
    for (let i = 0; i < n; i++) {
      if (mode[i] !== HOME) continue;
      mode[i] = LOOSE;
      down[i] = 0;
      wait[i] = now + 0.35 + Math.random() * 1.9;
      const a = home[i * 6 + 5];
      const push = 0.5 + Math.random() * 1.9;
      v.set([-Math.sin(a) * push + (Math.random() - 0.5), 0.2 + Math.random() * 1.5, Math.cos(a) * push + (Math.random() - 0.5)], i * 3);
      w.set([Math.random() * 14 - 7, Math.random() * 14 - 7, Math.random() * 14 - 7], i * 3);
    }
    cam.pitchTo = -0.34;
    cam.backTo = 1.15;
    busy = now + 60;
    // Nobody who asked for less movement sees them fall: they are on the floor by the next picture.
    if (still) for (const end = now + 12; now < end; now += 0.034) step(0.034);
  };
  const tidy = () => {
    fallen = false;
    arrange(order);
    for (let i = 0; i < n; i++) wait[i] = now + (still ? 0 : Math.random() * 2.4);
    cam.pitchTo = canvas.width / canvas.height < 0.8 ? 0.15 : 0.06;
    cam.backTo = 0.8;
    busy = now + 7;
  };

  // ---- One step of the clock. ----
  const turnTo = (o, x, y, z, ww, much) => {
    const d = live[o] * x + live[o + 1] * y + live[o + 2] * z + live[o + 3] * ww;
    const s = d < 0 ? -much : much;
    const k = 1 - much;
    const a = live[o] * k + x * s;
    const b = live[o + 1] * k + y * s;
    const c = live[o + 2] * k + z * s;
    const e = live[o + 3] * k + ww * s;
    const len = Math.sqrt(a * a + b * b + c * c + e * e) || 1;
    live[o] = a / len; live[o + 1] = b / len; live[o + 2] = c / len; live[o + 3] = e / len;
  };
  const spring = (i, x, y, z, k, c, dt) => {
    const o = i * 9;
    const u = i * 3;
    v[u] += (k * (x - live[o]) - c * v[u]) * dt;
    v[u + 1] += (k * (y - live[o + 1]) - c * v[u + 1]) * dt;
    v[u + 2] += (k * (z - live[o + 2]) - c * v[u + 2]) * dt;
    live[o] += v[u] * dt; live[o + 1] += v[u + 1] * dt; live[o + 2] += v[u + 2] * dt;
  };
  let landed = 0;
  const step = (dt) => {
    const turn = 1 - Math.exp(-7 * dt);
    const quick = bits || still ? 1 : 1 - Math.exp(-13 * dt);
    for (let i = 0; i < n; i++) {
      const o = i * 9;
      if (mode[i] === HOME) {
        // One that is looked for comes back, whatever year the shop was wound to.
        let want = lit[i] ? 0.85 : gone[i] ? -1 : 0;
        if (bits) want = Math.max(want, shown(slot[i]));
        if (i === hovered) want = 0.7;
        out[i] += (want - out[i]) * quick;
        live[o + 7] = Math.max(0, out[i]);
        if (now < wait[i]) continue;
        const h = i * 6;
        const move = out[i] * 0.1;
        const a = home[h + 5];
        const x = home[h] - Math.sin(a) * move;
        const y = home[h + 1];
        const z = home[h + 2] + Math.cos(a) * move;
        if (still || horse > 0) { live[o] = x; live[o + 1] = y; live[o + 2] = z; turnTo(o + 3, 0, home[h + 3], 0, home[h + 4], still ? 1 : turn); } else {
          spring(i, x, y, z, 52, 11.5, dt);
          turnTo(o + 3, 0, home[h + 3], 0, home[h + 4], turn);
        }
      } else if (mode[i] === LOOSE) {
        out[i] += ((i === hovered ? 0.6 : 0) - out[i]) * quick;
        live[o + 7] = out[i];
        if (now < wait[i]) { live[o] += (Math.random() - 0.5) * 0.004; live[o + 1] = home[i * 6 + 1] + (Math.random() - 0.5) * 0.006; continue; }
        if (down[i] === 2) continue;
        const u = i * 3;
        const r5 = i * 5;
        if (down[i] === 1) {
          live[o + 1] += (rest[r5] - live[o + 1]) * turn * 1.6;
          turnTo(o + 3, rest[r5 + 1], rest[r5 + 2], rest[r5 + 3], rest[r5 + 4], Math.min(1, turn * 1.6));
          if (now > wait[i] + 5) down[i] = 2;
          continue;
        }
        v[u + 1] -= 8.6 * dt;
        live[o] += v[u] * dt; live[o + 1] += v[u + 1] * dt; live[o + 2] += v[u + 2] * dt;
        const r = Math.sqrt(live[o] * live[o] + live[o + 2] * live[o + 2]);
        if (r > RADIUS - 0.12) {
          const [nx, nz] = [live[o] / r, live[o + 2] / r];
          live[o] = nx * (RADIUS - 0.12); live[o + 2] = nz * (RADIUS - 0.12);
          const into = v[u] * nx + v[u + 2] * nz;
          if (into > 0) { v[u] -= 1.5 * into * nx; v[u + 2] -= 1.5 * into * nz; }
        }
        const wx = w[u];
        const wy = w[u + 1];
        const wz = w[u + 2];
        const fast = Math.sqrt(wx * wx + wy * wy + wz * wz) || 1;
        const half = (fast * dt) / 2;
        const s = Math.sin(half) / fast;
        // `mul`, without the arrays: thousands of these fall at once.
        const ax = wx * s;
        const ay = wy * s;
        const az = wz * s;
        const aw = Math.cos(half);
        const bx = live[o + 3];
        const by = live[o + 4];
        const bz = live[o + 5];
        const bw = live[o + 6];
        live[o + 3] = aw * bx + ax * bw + ay * bz - az * by;
        live[o + 4] = aw * by - ax * bz + ay * bw + az * bx;
        live[o + 5] = aw * bz + ax * by - ay * bx + az * bw;
        live[o + 6] = aw * bw - ax * bx - ay * by - az * bz;
        const ground = height(live[o], live[o + 2]);
        if (live[o + 1] < ground + 0.05) {
          if (v[u + 1] < -1.6 && !still) {
            live[o + 1] = ground + 0.05;
            v[u + 1] *= -0.28; v[u] *= 0.6; v[u + 2] *= 0.6;
            w[u] *= 0.6; w[u + 1] *= 0.6; w[u + 2] *= 0.6;
          } else {
            const c = cell(live[o], live[o + 2]);
            const y = height(live[o], live[o + 2]);
            for (const k of [c, c - 1, c + 1, c - G, c + G]) if (k >= 0 && k < G * G) heap[k] = Math.max(heap[k], y * 0.75 + heap[k] * 0.25) + THICK * 0.82;
            const flat = mul(mul(ry(Math.random() * TAU), rx((Math.random() - 0.5) * 0.5)), rz((Math.random() < 0.5 ? 1 : -1) * (Math.PI / 2 + (Math.random() - 0.5) * 0.4)));
            rest.set([y + THICK * 0.6, ...flat], r5);
            down[i] = 1;
            wait[i] = now;
            landed++;
          }
        }
      }
    }
  };

  // Where the tapes with you belong, seen from where you stand.
  const placed = (i, h, dt) => {
    const o = i * 9;
    const half = Math.tan(cam.fov / 2);
    const aspect = canvas.width / canvas.height;
    const narrow = aspect < 0.8;
    const mid_ = 1 - band[0] - band[1]; // from -1, the foot of the page, to 1
    const free = band[1] - band[0];
    let [x, y, z, k] = [0, 0, 1, 80];
    let q;
    const front = ry(-Math.PI / 2);
    if (h.mode === HELD) {
      z = HIGH / (2 * half * Math.min(free * 0.86, 0.72));
      x = narrow ? 0 : -0.05;
      y = mid_ * half * z;
      q = mul(mul(rx(spin.x), ry(spin.y)), front);
      k = 95;
    } else if (h.mode === TABLE) {
      const many = table.length;
      // Far enough off to fit, and further while you hold another.
      z = Math.max(HIGH / (2 * half * free * 0.8), (many * 0.125 + 0.02) / (2 * half * aspect * (narrow ? 0.94 : 0.55)), 0.55) * (held >= 0 ? 1.5 : 1);
      const across = Math.min(0.155, (2 * half * z * aspect * 0.94) / Math.max(many, 1));
      const mid = h.k - (many - 1) / 2;
      const up = i === hovered;
      x = mid * across;
      y = mid_ * half * z - Math.abs(mid) * 0.006 + (up ? 0.022 : 0) + (still ? 0 : Math.sin(now * 1.3 + h.k) * 0.003);
      z -= up ? 0.1 : 0;
      q = mul(mul(ry(mid * -0.05 + (up && !still ? Math.sin(now * 2) * 0.12 : 0)), rz(mid * -0.02)), front);
    } else {
      // Your pile, a cairn of tapes. The higher up, the later each hears that you moved.
      const sunk = Math.max(0, pile.length - (narrow ? 4 : 11));
      z = 0.95;
      const luckily = ((films[i].id * 0.6180339) % 1) - 0.5;
      x = half * z * aspect - (narrow ? 0.11 : 0.15) + luckily * 0.022;
      y = (1 - 2 * band[2]) * half * z + THICK / 2 + 0.006 + (h.k - sunk) * (THICK + 0.0008);
      if (i === hovered) { x -= 0.03; }
      q = mul(ry(luckily * 0.35), rz(Math.PI / 2));
      k = Math.max(26, 90 - (h.k - sunk) * 6);
    }
    const { right, up, fwd } = cam;
    const p = [0, 1, 2].map((a) => [cam.x, cam.y, cam.z][a] + right[a] * x + up[a] * y + fwd[a] * z);
    if (still) { live.set(p, o); v.fill(0, i * 3, i * 3 + 3); } else {
      // In a few small steps, since these springs are stiff.
      for (let s = 0; s < 3; s++) spring(i, p[0], p[1], p[2], k, 2 * Math.sqrt(k) * 0.82, dt / 3);
    }
    const t = mul(cam.q, q);
    turnTo(o + 3, t[0], t[1], t[2], t[3], still ? 1 : 1 - Math.exp(-(h.mode === HELD ? 16 : 9) * dt));
    out[i] = 0;
    live[o + 7] = 0;
  };

  // ---- Bringing a tape to you, and putting it back. ----
  const take = (i, to, k) => {
    let h = heroes.get(i);
    if (!h) { h = { texture: picture(sleeve(films[i]), false) }; heroes.set(i, h); }
    h.mode = to;
    h.k = k;
    mode[i] = to;
    live[i * 9 + 8] = 1;
  };
  const back = (i) => {
    const h = heroes.get(i);
    if (!h) return;
    const k = pile.indexOf(i);
    if (k >= 0) { take(i, PILE, k); return; }
    gl.deleteTexture(h.texture);
    heroes.delete(i);
    mode[i] = HOME;
    wait[i] = now;
    busy = Math.max(busy, now + 3);
  };
  /** Lets go of the tape in your hand, at so many metres a second across and up. */
  const throw_ = (across, up) => {
    const i = held;
    const h = heroes.get(i);
    held = -1;
    gl.deleteTexture(h.texture);
    heroes.delete(i);
    table = table.filter((k) => k !== i);
    mode[i] = LOOSE;
    down[i] = 0;
    wait[i] = now;
    v.set([0, 1, 2].map((a) => cam.right[a] * across + cam.up[a] * up + cam.fwd[a] * 1.6), i * 3);
    w.set([Math.random() * 16 - 8, across * 3, Math.random() * 16 - 8], i * 3);
    busy = Math.max(busy, now + 8);
  };
  const setTable = (list) => {
    const old = table;
    table = list;
    old.filter((i) => !list.includes(i) && i !== held).forEach(back);
    list.forEach((i, k) => { if (i !== held) take(i, TABLE, k); });
  };
  const setHeld = (i) => {
    if (held === i) return;
    const old = held;
    held = i;
    if (old >= 0) { const k = table.indexOf(old); if (k >= 0) take(old, TABLE, k); else back(old); }
    if (i >= 0) { take(i, HELD, 0); Object.assign(spin, { x: 0, y: still ? 0 : -4.6, vy: 0, goal: 0 }); }
  };
  const setPile = (list) => {
    const old = pile;
    pile = list;
    old.filter((i) => !list.includes(i) && i !== held && !table.includes(i)).forEach(back);
    list.forEach((i, k) => { if (i !== held && !table.includes(i)) take(i, PILE, k); });
  };

  // ---- Seeing. ----
  const see = new Float32Array(16);
  const look_ = () => {
    const portrait = canvas.width / canvas.height;
    cam.fov = portrait < 0.8 ? FOV * 1.2 : FOV;
    const [sy, cy, sp, cp] = [Math.sin(cam.yaw), Math.cos(cam.yaw), Math.sin(cam.pitch), Math.cos(cam.pitch)];
    const jolt = shake * 0.03;
    cam.x = -sy * cam.back + (Math.random() - 0.5) * jolt;
    cam.z = cy * cam.back + (Math.random() - 0.5) * jolt;
    cam.y = EYE + (Math.random() - 0.5) * jolt;
    cam.fwd = [sy * cp, sp, -cy * cp];
    cam.right = [cy, 0, sy];
    cam.up = [-sy * sp, cp, cy * sp];
    cam.q = mul(ry(-cam.yaw), rx(cam.pitch));
    const f = 1 / Math.tan(cam.fov / 2);
    const [near, far] = [0.04, 9];
    const { right: r, up: u, fwd: d } = cam;
    const to = (a) => -(a[0] * cam.x + a[1] * cam.y + a[2] * cam.z);
    const rows = [
      [...r.map((x) => (x * f) / portrait), (to(r) * f) / portrait],
      [...u.map((x) => x * f), to(u) * f],
      [0, 0, 0, 0],
      [...d, to(d)],
    ];
    const [A, B] = [(far + near) / (far - near), (-2 * far * near) / (far - near)];
    rows[2] = [d[0] * A, d[1] * A, d[2] * A, to(d) * A + B];
    for (let c = 0; c < 4; c++) for (let l = 0; l < 4; l++) see[c * 4 + l] = rows[l][c];
  };
  const torch = () => {
    const half = Math.tan(cam.fov / 2);
    const [x, y] = [pointer.x * half * (canvas.width / canvas.height), pointer.y * half];
    const t = [0, 1, 2].map((a) => cam.fwd[a] + cam.right[a] * x + cam.up[a] * y);
    const len = Math.hypot(...t);
    return t.map((a) => a / len);
  };
  const use = ({ p, at: u }) => {
    gl.useProgram(p);
    gl.uniformMatrix4fv(u.uSee, false, see);
    if (u.uCam) { gl.uniform3f(u.uCam, cam.x, cam.y, cam.z); gl.uniform3fv(u.uTorch, torch()); gl.uniform1f(u.uOn, lights); gl.uniform1f(u.uDim, dim); gl.uniform1f(u.uSelf, 0); }
    if (u.uFind) { gl.uniform1f(u.uFind, find); gl.uniform1f(u.uWrite, bits ? 1 : 0); }
    if (u.uTitles) { gl.uniform1i(u.uTitles, 0); gl.uniform1i(u.uSleeve, 1); gl.uniform1i(u.uPictures, 3); }
    if (u.uSigns) { gl.uniform1i(u.uSigns, 1); gl.uniform1i(u.uCarpet, 2); }
  };
  const drawAll = () => { gl.bindVertexArray(all); gl.drawArraysInstanced(gl.TRIANGLES, 0, 36, sent); };
  const drawHeroes = (which) => {
    gl.clear(gl.DEPTH_BUFFER_BIT);
    gl.bindVertexArray(one);
    gl.activeTexture(gl.TEXTURE1);
    if (which.at.uHero) { gl.uniform1f(which.at.uHero, 1); gl.uniform1f(which.at.uSelf, 1); gl.uniform1f(which.at.uFind, 0); gl.uniform1f(which.at.uWrite, 0); }
    for (const [i, h] of heroes) {
      gl.bindTexture(gl.TEXTURE_2D, h.texture);
      gl.bindBuffer(gl.ARRAY_BUFFER, oneMoving);
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, live.subarray(i * 9, i * 9 + 9));
      gl.bindBuffer(gl.ARRAY_BUFFER, oneFixed);
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, h.fixed ??= painted([i]));
      gl.drawArraysInstanced(gl.TRIANGLES, 0, 36, 1);
    }
  };
  const gather = () => {
    const tall = Math.tan(cam.fov / 2);
    const wide = (tall * canvas.width) / canvas.height;
    // As far as a tape's corner is from its middle, along the slant of the view's edge.
    const [rw, rh] = [REACH * Math.hypot(1, wide), REACH * Math.hypot(1, tall)];
    const [f0, f1, f2] = cam.fwd;
    const [r0, , r2] = cam.right;
    const [u0, u1, u2] = cam.up;
    sent = 0;
    for (let i = 0; i < n; i++) {
      const o = i * 9;
      const x = live[o] - cam.x;
      const y = live[o + 1] - cam.y;
      const z = live[o + 2] - cam.z;
      const deep = x * f0 + y * f1 + z * f2;
      if (deep < -REACH || Math.abs(x * r0 + z * r2) > deep * wide + rw || Math.abs(x * u0 + y * u1 + z * u2) > deep * tall + rh) continue;
      if (live[o + 8] === 0 || heroes.has(i)) continue;
      const to = sent * 9;
      for (let k = 0; k < 9; k++) sentLive[to + k] = live[o + k];
      for (let k = 0; k < 4; k++) sentPaint[sent * 4 + k] = paint[i * 4 + k];
      sent++;
    }
    gl.bindBuffer(gl.ARRAY_BUFFER, moving);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, sentLive, 0, sent * 9);
    gl.bindBuffer(gl.ARRAY_BUFFER, fixed);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, sentPaint, 0, sent * 4);
  };

  const under = () => {
    // Everything drawn once more, in one pixel: the one the pointer is over.
    const [W, H] = [canvas.width, canvas.height];
    const [x, y] = [Math.floor(((pointer.x + 1) / 2) * W), Math.floor(((pointer.y + 1) / 2) * H)];
    gl.bindFramebuffer(gl.FRAMEBUFFER, pickAt);
    gl.viewport(-x, -y, W, H);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    use(picks);
    drawAll();
    drawHeroes(picks);
    const got = new Uint8Array(4);
    gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, got);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    return got[0] + got[1] * 256 - 1;
  };

  /** The tape nearest to where you are looking, which is never a gap between two. */
  const ahead = () => {
    look_();
    const { fwd, x, y, z } = cam;
    // Where the way you look meets the shelves, or before that the floor.
    const a = fwd[0] ** 2 + fwd[2] ** 2;
    const b = x * fwd[0] + z * fwd[2];
    let t = (-b + Math.sqrt(Math.max(0, b * b - a * (x * x + z * z - RADIUS * RADIUS)))) / a;
    if (fwd[1] < 0) t = Math.min(t, -y / fwd[1]);
    const p = [x + fwd[0] * t, y + fwd[1] * t, z + fwd[2] * t];
    let best = 0;
    let least = 1e9;
    for (let i = 0; i < n; i++) {
      if (mode[i] > LOOSE) continue;
      const o = i * 9;
      const d = (live[o] - p[0]) ** 2 + (live[o + 1] - p[1]) ** 2 + (live[o + 2] - p[2]) ** 2;
      if (d < least) { least = d; best = i; }
    }
    return best;
  };
  const aim = () => { pointer.on = pointer.moved = pointer.none = true; };

  // ---- The hand. ----
  const fingers = new Map();
  let drag = null;
  const whereIs = (e) => { const b = canvas.getBoundingClientRect(); pointer.x = ((e.clientX - b.left) / b.width) * 2 - 1; pointer.y = 1 - ((e.clientY - b.top) / b.height) * 2; };
  canvas.addEventListener("pointerdown", (e) => {
    canvas.setPointerCapture(e.pointerId);
    fingers.set(e.pointerId, [e.clientX, e.clientY]);
    whereIs(e);
    const i = under();
    drag = { far: 0, tape: i, turning: i >= 0 && i === held, t: performance.now(), vx: 0, vy: 0 };
    cam.to = null;
    if (!drag.turning) cam.yawV = 0;
    on.touch?.();
  });
  canvas.addEventListener("pointermove", (e) => {
    whereIs(e);
    pointer.moved = pointer.on = true;
    pointer.none = false;
    const f = fingers.get(e.pointerId);
    if (!f || !drag) return;
    const [dx, dy] = [e.clientX - f[0], e.clientY - f[1]];
    if (fingers.size === 2) {
      const other = [...fingers].find(([id]) => id !== e.pointerId)[1];
      const [was, is] = [Math.hypot(f[0] - other[0], f[1] - other[1]), Math.hypot(e.clientX - other[0], e.clientY - other[1])];
      cam.backTo = clamp(cam.backTo - (is - was) * 0.006, -1.2, 1.25);
      drag.far = 99;
    }
    fingers.set(e.pointerId, [e.clientX, e.clientY]);
    if (fingers.size > 1) return;
    drag.far += Math.abs(dx) + Math.abs(dy);
    const dt = Math.max(1, performance.now() - drag.t) / 1000;
    drag.t = performance.now();
    drag.vx = drag.vx * 0.5 + (dx / dt) * 0.5;
    drag.vy = drag.vy * 0.5 + (dy / dt) * 0.5;
    if (drag.turning) {
      spin.goal = null;
      spin.y += dx * 0.011; spin.x = clamp(spin.x + dy * 0.008, -1.3, 1.3);
      spin.vy = spin.vy * 0.5 + ((dx * 0.011) / dt) * 0.5;
    } else {
      const slow = 0.0034 * clamp((cam.back + RADIUS) / 2.4, 0.3, 1.2);
      cam.yaw -= dx * slow;
      cam.pitch = clamp(cam.pitch + dy * slow, -0.75, 0.6);
      cam.pitchTo = null;
      cam.yawV = cam.yawV * 0.6 + ((-dx * slow) / dt) * 0.4;
    }
  });
  const lift = (e) => {
    fingers.delete(e.pointerId);
    if (!drag || fingers.size) return;
    if (still) cam.yawV = spin.vy = 0;
    if (performance.now() - drag.t > 90) { spin.vy = drag.turning ? 0 : spin.vy; if (!drag.turning) cam.yawV = 0; }
    const fast = Math.hypot(drag.vx, drag.vy);
    if (drag.turning && held >= 0 && fast > 900 && performance.now() - drag.t < 90 && under() !== held) {
      // Dragged off and let go of: thrown. Your pile is down and to the right.
      const film = films[held];
      if (drag.vx > 0 && drag.vy > drag.vx * 0.25) on.toss?.(film, true);
      else { throw_((drag.vx / fast) * 2.6, 0.8 - (drag.vy / fast) * 2.6); on.toss?.(film, false); }
    } else if (drag.far < 7 && e.type === "pointerup") {
      if (drag.tape >= 0) on.pick?.(films[drag.tape], ["home", "loose", "held", "table", "pile"][mode[drag.tape]]);
      else on.miss?.();
    }
    drag = null;
  };
  canvas.addEventListener("pointerup", lift);
  canvas.addEventListener("pointercancel", lift);
  canvas.addEventListener("pointerleave", () => { pointer.on = false; pointer.moved = true; });
  canvas.addEventListener("wheel", (e) => {
    e.preventDefault();
    if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) cam.yawV = clamp(cam.yawV + e.deltaX * 0.004, -9, 9);
    else cam.backTo = clamp(cam.backTo + e.deltaY * 0.0022, -1.2, 1.25);
  }, { passive: false });

  // ---- The clock. ----
  let ratio = strong ? Math.min(devicePixelRatio || 1, 2) : 0.6;
  let slow = 0;
  let settled = 1e9;
  let sheet = 0;
  let last = 0;
  let since = 0;
  const frame = (ms) => {
    if (gl.isContextLost()) return;
    requestAnimationFrame(frame);
    const dt = Math.min(0.034, (ms - last) / 1000 || 0.016);
    // A machine that can't keep up gets fewer pixels, not fewer pictures. Opening the shop is slow
    // on any machine, and says nothing about it.
    if (ms - last > 30 && settled < now) slow += Math.min(4, (ms - last) / 30); else slow = Math.max(0, slow - 0.25);
    if (slow > 60 && ratio > 0.4) { ratio = Math.max(0.4, ratio * 0.75); slow = 0; }
    last = ms;
    now += dt;
    const [W, H] = [Math.round(canvas.clientWidth * ratio), Math.round(canvas.clientHeight * ratio)];
    if (canvas.width !== W || canvas.height !== H) { canvas.width = W; canvas.height = H; }
    if (!W || !H) return;

    // The titles, a sheet at a time, and its tapes set off as each is written.
    if (sheet < sheets) {
      const c = document.createElement("canvas").getContext("2d", { alpha: false });
      c.canvas.width = c.canvas.height = SHEET;
      c.fillStyle = "#000"; c.fillRect(0, 0, SHEET, SHEET);
      c.fillStyle = "#fff"; c.textAlign = "center"; c.textBaseline = "middle";
      for (let k = 0; k < PER_SHEET; k++) {
        const i = sheet * PER_SHEET + k;
        if (i >= n) break;
        spine(c, films[i], (k % 8) * CELL_W + 6, Math.floor(k / 8) * CELL_H, CELL_W - 12, CELL_H);
        wait[i] = now + (still ? 0 : Math.random() * 1.1);
      }
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D_ARRAY, titles);
      gl.texSubImage3D(gl.TEXTURE_2D_ARRAY, 0, 0, 0, sheet, SHEET, SHEET, 1, gl.RED, gl.UNSIGNED_BYTE, c.canvas);
      sheet++;
      if (sheet === sheets) {
        settled = now + 3;
        gl.generateMipmap(gl.TEXTURE_2D_ARRAY);
        gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      }
      busy = now + 5;
      on.shelved?.(Math.min(n, sheet * PER_SHEET));
    }

    // You.
    if (cam.to !== null) {
      const d = ((((cam.to - cam.yaw) % TAU) + TAU * 1.5) % TAU) - Math.PI;
      if (still) { cam.yaw += d; cam.to = null; } else {
        cam.yawV += (d * 16 - cam.yawV * 8) * dt;
        cam.yaw += cam.yawV * dt;
        if (Math.abs(d) < 0.003 && Math.abs(cam.yawV) < 0.01) { cam.to = null; cam.yawV = 0; }
      }
    } else if (still) { if (!drag) { cam.yaw += cam.yawV * 0.5; cam.yawV = 0; } } else if (!drag || drag.turning) { cam.yaw += cam.yawV * dt; cam.yawV *= Math.exp(-0.55 * dt); if (Math.abs(cam.yawV) < 0.004) cam.yawV = 0; }
    const ease = still ? 1 : 1 - Math.exp(-5 * dt);
    cam.back += (cam.backTo - cam.back) * ease;
    if (cam.pitchTo !== null) { cam.pitch += (cam.pitchTo - cam.pitch) * (still ? 1 : ease * 0.6); if (Math.abs(cam.pitchTo - cam.pitch) < 0.002) cam.pitchTo = null; }
    if (!drag?.turning) { spin.y += spin.vy * dt; spin.vy *= Math.exp(-1.6 * dt); if (Math.abs(spin.vy) < 0.25) { spin.goal ??= Math.round(spin.y / Math.PI) * Math.PI; spin.y += (spin.goal - spin.y) * ease * 0.7; spin.x += -spin.x * ease * 0.6; } }
    // The horse is for whoever spins it, and not for the shop turning to a tape.
    const race = Math.abs(cam.yawV) > 2.7 && cam.to === null && !fallen && !still && heroes.size - pile.length <= 0;
    if (race && horse === 0) on.horse?.();
    const was = horse;
    horse = race ? 0.4 : Math.max(0, horse - dt);
    if (was > 0 && horse === 0) busy = Math.max(busy, now + 2);
    shake = Math.max(0, shake - dt * 0.33);
    lights += (power - lights) * (1 - Math.exp(-9 * dt));
    dim += ((held >= 0 || table.length ? 0.72 : 0) - dim) * ease;
    find += ((finding ? 1 : horse > 0 || saying ? 1 : 0) - find) * ease;

    look_();
    paintWall(dt);
    if (bits || hovered >= 0) busy = Math.max(busy, now + 1.2);
    if (now < busy) step(dt);
    if (landed && now > 0) { on.land?.(landed); landed = 0; }
    for (const [i, h] of heroes) placed(i, h, dt);
    gather();

    gl.viewport(0, 0, W, H);
    gl.clearColor(0.03, 0.03, 0.035, 1);
    gl.enable(gl.DEPTH_TEST);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    use(walls);
    gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, signTexture);
    gl.activeTexture(gl.TEXTURE2); gl.bindTexture(gl.TEXTURE_2D, rug);
    gl.bindVertexArray(room);
    gl.drawArrays(gl.TRIANGLES, 0, built.length / 9);
    use(tapes);
    gl.uniform1f(tapes.at.uHero, 0);
    gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D_ARRAY, titles);
    gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, rug);
    gl.activeTexture(gl.TEXTURE3); gl.bindTexture(gl.TEXTURE_2D_ARRAY, covers);
    drawAll();
    drawHeroes(tapes);

    // Asking the card what is under the pointer makes it stop and answer, so not at every picture.
    if ((pointer.moved || (++since > 5 && (cam.yawV || now < busy))) && !drag && horse === 0) {
      since = 0;
      pointer.moved = false;
      const i = !pointer.on ? -1 : pointer.none ? ahead() : under();
      if (i !== hovered) { hovered = i; busy = Math.max(busy, now + 1.2); on.hover?.(i < 0 ? null : films[i], i < 0 ? "" : ["home", "loose", "held", "table", "pile"][mode[i]]); }
    }
  };

  // Everything starts in a heap of air in the middle, and finds its shelf.
  for (let i = 0; i < n; i++) {
    const a = Math.random() * TAU;
    const r = 0.25 + Math.random() * 0.55;
    live.set([Math.sin(a) * r, 0.2 + Math.random() * 2.9, Math.cos(a) * r, 0, Math.sin(a), 0, Math.cos(a), 0, 1], i * 9);
    v.set([Math.cos(a) * 3.4, 0, -Math.sin(a) * 3.4], i * 3);
  }
  if (canvas.clientWidth / canvas.clientHeight < 0.8) cam.pitch = 0.15;
  arrange("kind", true);
  if (still) for (let i = 0; i < n; i++) live.set([home[i * 6], home[i * 6 + 1], home[i * 6 + 2], 0, home[i * 6 + 3], 0, home[i * 6 + 4], 0, 1], i * 9);
  requestAnimationFrame(frame);

  const ids = (list) => list.map((id) => at.get(id)).filter((i) => i !== undefined);
  return {
    arrange: (kind) => { if (fallen) tidy(); arrange(kind); on.moved?.(); },
    lights: (yes) => { power = yes ? 1 : 0; },
    /** Pulls out the tapes `which` is true of, and turns to the nearest. */
    find: (which) => {
      let best = -1;
      let nearest = 9;
      let many = 0;
      for (let i = 0; i < n; i++) {
        lit[i] = which && which(films[i]) ? 1 : 0;
        if (!lit[i]) continue;
        many++;
        const d = Math.abs(((((home[i * 6 + 5] - cam.yaw) % TAU) + TAU * 1.5) % TAU) - Math.PI);
        if (d < nearest) { nearest = d; best = i; }
      }
      finding = many > 0 && many < n;
      if (best >= 0 && finding) { cam.to = home[best * 6 + 5]; }
      busy = now + 3;
      return many;
    },
    face: (id) => { const i = at.get(id); if (i !== undefined) cam.to = home[i * 6 + 5]; },
    hold: (id) => setHeld(id === null ? -1 : (at.get(id) ?? -1)),
    lay: (list) => setTable(ids(list)),
    /** Lays one more beside those that are out. */
    add: (id) => { const [i] = ids([id]); if (i !== undefined && !table.includes(i)) setTable([...table, i]); },
    pile: (list) => setPile(ids(list)),
    band: (from, to, counter) => { band = [from, to, counter]; },
    /** What the program told us of a film since: its box is drawn again with it. */
    learn: (film) => {
      const i = at.get(film.id);
      if (i === undefined) return;
      Object.assign(films[i], { cast: film.cast, about: film.about });
      const h = heroes.get(i);
      if (h) h.texture = picture(sleeve(films[i]), false, h.texture);
    },
    flip: () => { spin.goal = Math.round((spin.goal ?? spin.y) / Math.PI) * Math.PI + Math.PI; spin.vy = 0; if (still) spin.y = spin.goal; },
    say: (text) => { saying = still || !text ? null : { text: text.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toUpperCase(), x: 135 }; busy = Math.max(busy, now + 2); },
    rewind: (year) => {
      let last = -1;
      for (let i = 0; i < n; i++) {
        gone[i] = films[i].year > year ? 1 : 0;
        if (!gone[i] && films[i].year && (last < 0 || slot[i] > slot[last])) last = i;
      }
      // Shelved by year, the shop turns to where it now ends.
      if (order === "year" && last >= 0) cam.to = home[last * 6 + 5];
      busy = now + 3;
    },
    turn: (much) => { cam.to = null; cam.yawV = clamp(cam.yawV + much, -9, 9); aim(); },
    /** The film straight ahead, for whoever has no pointer. */
    ahead: () => films[ahead()],
    drift: () => { if (!drag && cam.to === null && Math.abs(cam.yawV) < 0.09) cam.yawV = 0.09; },
    tilt: (much) => { aim(); cam.pitchTo = clamp(cam.pitch + much, -0.75, 0.6); },
    zoom: (much) => { cam.backTo = clamp(cam.backTo + much, -1.2, 1.25); },
    quake,
    tidy,
    /** How fast it turns, in radians a second. */
    get speed() { return cam.yawV; },
    get fallen() { return fallen; },
    get lights_() { return power === 1; },
  };
};
