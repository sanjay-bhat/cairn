// Starts a program that serves (everything after `--`, and `serve.crn`) many times, asks it
// one thing, and interrupts it twice, a few milliseconds apart: a terminal's Ctrl-C reaches the
// program itself, and `cairn run` hands it on too. When the second comes while Node is
// leaving, its handlers are off already and it ends Node: about one try in three, with 2 to 6
// ms between the two. The program was over by then, and the command has to say so. Later
// still it is npm's `cairn` that is leaving, and it has to end as it was about to. Prints how
// many tries ended which way.
import { spawn } from "node:child_process";

const [command, ...args] = process.argv.slice(process.argv.indexOf("--") + 1);
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

async function twice(gap) {
  const child = spawn(command, args, { stdio: ["ignore", "ignore", "pipe"], detached: true });
  let err = "";
  const ended = new Promise((done) => child.on("close", (code, signal) => done(code ?? signal)));
  const port = await new Promise((found, failed) => {
    child.stderr.on("data", (d) => {
      const m = /"event":"http\.listening".*?"port":(\d+)/.exec((err += d));
      if (m) found(Number(m[1]));
    });
    ended.then((how) => failed(new Error(`it ended before it listened (${how}): ${err}`)));
  });
  const answer = await fetch(`http://127.0.0.1:${port}/hello`).then((r) => r.status);
  process.kill(-child.pid, "SIGINT");
  await sleep(gap);
  try {
    process.kill(-child.pid, "SIGINT");
  } catch {
    // All of it is gone already.
  }
  return `answered ${answer}, ended ${await ended}`;
}

const seen = new Map();
const tries = Array.from({ length: 24 }, (_, i) => 1 + i);
await Promise.all(
  Array.from({ length: 3 }, async () => {
    for (let gap; (gap = tries.pop()) !== undefined; ) {
      const how = await twice(gap);
      seen.set(how, (seen.get(how) ?? 0) + 1);
    }
  }),
);
for (const [how, times] of [...seen].sort()) console.log(`${how}: ${times}`);
process.exit(0);
