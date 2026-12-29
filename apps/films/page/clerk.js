// The clerk: a television with a face. It is drawn small and shown large, so that it looks
// like what it is.

const W = 96;
const H = 72;
const GLASS = "#0d2a2c";
const LIT = "#b9ffe0";
const WARM = "#ffcf4a";
const RED = "#ff6a4d";

export const makeClerk = (canvas) => {
  canvas.width = W;
  canvas.height = H;
  const c = canvas.getContext("2d");
  const eye = { x: 0, y: 0 };
  let mood = "idle";
  let since = 0;
  let mouth = 0;
  let blink = 2;
  let look = { x: 0, y: 0 };
  let zap = 0.5;
  let last = 0;

  const rect = (x, y, w, h) => c.fillRect(Math.round(x), Math.round(y), Math.round(w), Math.round(h));

  const snow = (much) => {
    for (let i = 0; i < W * H * much; i++) {
      c.fillStyle = Math.random() < 0.5 ? LIT : "#04100f";
      rect(Math.random() * W, Math.random() * H, 1 + Math.random() * 3, 1);
    }
  };

  const eyes = (open, dx, dy, lid = 0) => {
    for (const side of [-1, 1]) {
      const x = W / 2 + side * 19;
      const h = 22 * open;
      c.fillStyle = LIT;
      rect(x - 9, 30 - h / 2, 18, Math.max(h, 2));
      if (open > 0.3) {
        c.fillStyle = GLASS;
        rect(x - 4 + dx * 4, 26 + dy * 5, 8, 9 * Math.min(1, open));
        c.fillStyle = LIT;
        rect(x - 3 + dx * 4, 27 + dy * 5, 2, 2);
      }
      if (lid) {
        c.fillStyle = GLASS;
        for (let i = 0; i < 18; i++) rect(x - 9 + i, 18, 1, side * lid > 0 ? 2 + (17 - i) * 0.4 : 2 + i * 0.4);
      }
    }
  };

  const frame = (now) => {
    const t = now / 1000;
    const dt = Math.min(0.05, t - last || 0);
    last = t;
    since += dt;
    blink -= dt;
    if (blink < -0.13) blink = 1.6 + Math.random() * 4;
    mouth = Math.max(0, mouth - dt * 5);
    zap = Math.max(0, zap - dt * 2);
    look.x += (eye.x - look.x) * Math.min(1, dt * 9);
    look.y += (eye.y - look.y) * Math.min(1, dt * 9);

    c.fillStyle = GLASS;
    c.fillRect(0, 0, W, H);

    if (mood === "asleep") {
      // What a set does when nobody has touched it: a lost tape drifts from corner to corner.
      const x = 6 + Math.abs(((t * 17) % (2 * (W - 34))) - (W - 34));
      const y = 5 + Math.abs(((t * 11) % (2 * (H - 24))) - (H - 24));
      c.fillStyle = [LIT, WARM, RED][Math.floor(t / 5) % 3];
      rect(x, y, 24, 14);
      c.fillStyle = GLASS;
      rect(x + 4, y + 4, 5, 5);
      rect(x + 15, y + 4, 5, 5);
      rect(x + 10, y + 5, 4, 3);
    } else if (mood === "looking") {
      // Going through the channels.
      const channel = Math.floor(t * 5) % 4;
      if (channel === 0) snow(0.12);
      if (channel === 2) {
        [LIT, WARM, "#4fd1c5", "#7ad66f", "#e979c0", RED, "#5a7bff"].forEach((color, i) => {
          c.fillStyle = color;
          rect((i * W) / 7, 58, W / 7 + 1, 14);
        });
      }
      eyes(0.8, Math.sin(t * 4), -0.9);
      c.fillStyle = LIT;
      for (let i = 0; i < 3; i++) if (Math.floor(t * 4) % 4 > i) rect(W / 2 - 9 + i * 8, 53, 3, 3);
    } else if (mood === "shocked") {
      const j = Math.random() * 2 - 1;
      c.save();
      c.translate(j, -j);
      eyes(1.35, Math.random() * 0.8 - 0.4, Math.random() * 0.8 - 0.4);
      c.fillStyle = RED;
      rect(W / 2 - 8, 48, 16, 16);
      c.fillStyle = "#3a0b06";
      rect(W / 2 - 5, 51, 10, 10);
      c.restore();
      if (Math.random() < 0.3) snow(0.05);
    } else if (mood === "happy") {
      c.fillStyle = LIT;
      for (const side of [-1, 1]) {
        for (let i = -9; i <= 9; i++) rect(W / 2 + side * 19 + i, 24 + (i * i) / 9, 1, 4);
      }
      for (let i = -16; i <= 16; i++) rect(W / 2 + i, 57 - (i * i) / 26, 1, 4);
    } else {
      const open = blink < 0 ? 0.08 : 1;
      eyes(open, look.x, look.y, mood === "cross" ? 1 : 0);
      c.fillStyle = mood === "cross" ? RED : LIT;
      if (mouth > 0.02) {
        for (let i = -15; i <= 15; i += 3) {
          const h = 1 + Math.abs(Math.sin(t * 23 + i * 1.7)) * 13 * mouth * (1 - Math.abs(i) / 22);
          rect(W / 2 + i, 55 - h / 2, 2, h);
        }
      } else if (mood === "cross") {
        for (let i = -11; i <= 11; i++) rect(W / 2 + i, 53 + (i * i) / 30, 1, 2);
      } else {
        for (let i = -11; i <= 11; i++) rect(W / 2 + i, 57 - (i * i) / 40, 1, 2);
      }
    }
    if (zap > 0) snow(zap * 0.6);
    if ((mood === "happy" && since > 2.2) || (mood === "shocked" && since > 5) || (mood === "cross" && since > 3)) clerk.mood = "idle";
  };

  const clerk = {
    frame,
    /** Which way it looks: each from -1 to 1. */
    see: (x, y) => { eye.x = Math.max(-1, Math.min(1, x)); eye.y = Math.max(-1, Math.min(1, y)); },
    /** A piece of what it says has come. */
    say: () => { mouth = 1; if (mood !== "idle") clerk.mood = "idle"; },
    get mood() { return mood; },
    set mood(to) {
      if (to !== mood) zap = to === "idle" ? 0.25 : 0.6;
      mood = to;
      since = 0;
    },
  };
  return clerk;
};
