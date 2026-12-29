// Every sound in the shop is made here, out of noise and a few tones. Nothing plays until
// somebody turns it on.

let ctx = null;
let out = null;
let hum = null;
export const sound = { on: false };

const noise = (() => {
  let made = null;
  return () => {
    if (made) return made;
    made = ctx.createBuffer(1, ctx.sampleRate, ctx.sampleRate);
    const d = made.getChannelData(0);
    for (let i = 0; i < d.length; i++) d[i] = Math.random() * 2 - 1;
    return made;
  };
})();

export const setSound = (on) => {
  sound.on = on;
  if (on && !ctx) {
    ctx = new AudioContext();
    out = ctx.createGain();
    out.connect(ctx.destination);
    // The strip lights.
    hum = ctx.createGain();
    hum.gain.value = 0.012;
    for (const [hz, much] of [[100, 1], [200, 0.5], [301, 0.2]]) {
      const o = ctx.createOscillator();
      const g = ctx.createGain();
      o.frequency.value = hz;
      g.gain.value = much;
      o.connect(g).connect(hum);
      o.start();
    }
    hum.connect(out);
  }
  if (!ctx) return;
  if (on) ctx.resume();
  out.gain.setTargetAtTime(on ? 0.8 : 0, ctx.currentTime, 0.05);
};
export const setHum = (on) => { if (hum) hum.gain.setTargetAtTime(on ? 0.012 : 0, ctx.currentTime, 0.02); };

const burst = (hz, q, much, length, kind = "bandpass", when = 0) => {
  if (!sound.on) return;
  const at = ctx.currentTime + when;
  const s = ctx.createBufferSource();
  s.buffer = noise();
  const f = ctx.createBiquadFilter();
  f.type = kind;
  f.frequency.value = hz;
  f.Q.value = q;
  const g = ctx.createGain();
  g.gain.setValueAtTime(much, at);
  g.gain.exponentialRampToValueAtTime(0.0001, at + length);
  s.connect(f).connect(g).connect(out);
  s.start(at, Math.random() * 0.5, length);
};
const tone = (from, to, much, length, kind = "sine", when = 0) => {
  if (!sound.on) return;
  const at = ctx.currentTime + when;
  const o = ctx.createOscillator();
  o.type = kind;
  o.frequency.setValueAtTime(from, at);
  o.frequency.exponentialRampToValueAtTime(Math.max(to, 1), at + length);
  const g = ctx.createGain();
  g.gain.setValueAtTime(much, at);
  g.gain.exponentialRampToValueAtTime(0.0001, at + length);
  o.connect(g).connect(out);
  o.start(at);
  o.stop(at + length);
};

export const play = {
  tick: () => burst(3200, 4, 0.06, 0.03),
  pull: () => { burst(900, 1, 0.35, 0.12); burst(2400, 3, 0.18, 0.05, "bandpass", 0.05); },
  clack: () => { burst(1500, 2, 0.6, 0.06); tone(190, 90, 0.3, 0.09); },
  whoosh: () => burst(500, 0.7, 0.3, 0.45),
  swarm: () => { for (let i = 0; i < 40; i++) burst(900 + Math.random() * 1800, 3, 0.12, 0.05, "bandpass", Math.random() * 1.6); },
  static: () => burst(4000, 0.4, 0.1, 0.25, "highpass"),
  blip: () => tone(520 + Math.random() * 260, 480, 0.03, 0.05, "square"),
  print: () => { for (let i = 0; i < 9; i++) burst(2600, 6, 0.16, 0.05, "bandpass", i * 0.07); },
  tear: () => burst(3000, 0.6, 0.3, 0.22, "highpass"),
  lever: () => { burst(400, 2, 0.7, 0.09); tone(120, 60, 0.4, 0.12); },
  quake: () => {
    tone(70, 28, 0.9, 3.2, "sawtooth");
    for (let i = 0; i < 90; i++) burst(500 + Math.random() * 1500, 2, 0.3, 0.09, "bandpass", 0.2 + Math.random() * 2.6);
  },
};
