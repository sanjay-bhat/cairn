// Starts a program that serves (everything after `--`, and `serve-stuck.crn`) three times
// at once, and tells the command to stop while a handler computes without pausing. Prints
// how each ended, and that nothing it started is still running.
import { spawn } from "node:child_process";

const [command, ...args] = process.argv.slice(process.argv.indexOf("--") + 1);
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

async function stopped(path, signals) {
  const child = spawn(command, args, { stdio: ["ignore", "pipe", "pipe"], detached: true });
  let out = "";
  let err = "";
  child.stdout.on("data", (d) => (out += d));
  const ended = new Promise((done) => child.on("close", (code, signal) => done(code ?? signal)));
  const port = await new Promise((found, failed) => {
    child.stderr.on("data", (d) => {
      const m = /"event":"http\.listening".*?"port":(\d+)/.exec((err += d));
      if (m) found(Number(m[1]));
    });
    ended.then((how) => failed(new Error(`it ended before it listened (${how}): ${err}${out}`)));
  });
  // One answered first, so the next goes straight to its handler.
  await fetch(`http://127.0.0.1:${port}/`).then((r) => r.text());
  const answer = fetch(`http://127.0.0.1:${port}${path}`).then((r) => r.status, () => "none");
  await sleep(700);
  const told = performance.now();
  for (const [signal, wait] of signals) {
    process.kill(child.pid, signal);
    await sleep(wait);
  }
  // A command that never ends would hold the test for good.
  const how = await Promise.race([ended, sleep(25_000).then(() => "still running")]);
  const seconds = (performance.now() - told) / 1000;
  // Everything it started is in its group, which a signal finds empty when all are gone.
  let left = "something";
  try {
    process.kill(-child.pid, "SIGKILL");
  } catch {
    left = "nothing";
  }
  const said = err.split("\n").filter((l) => l !== "" && !l.startsWith("{")).join(" | ");
  return { how, seconds, line: `answer ${await answer}, ended ${how}, left running: ${left}, printed: ${out.trim() || "nothing"}, said: ${said || "nothing"}` };
}

const [once, twice, busy] = await Promise.all([
  stopped("/forever", [["SIGTERM", 0]]),
  stopped("/forever", [["SIGINT", 1300], ["SIGINT", 0]]),
  stopped("/busy", [["SIGTERM", 0]]),
]);
const within = (s, from, to) => (s >= from && s <= to ? "in time" : `after ${s.toFixed(1)} s`);
console.log(`told once: ${once.line}; ${within(once.seconds, 9.5, 20)}`);
console.log(`told twice: ${twice.line}; ${within(twice.seconds, 2, 8)}`);
console.log(`a handler that ends: ${busy.line}; ${within(busy.seconds, 1, 9)}`);
process.exit(0);
