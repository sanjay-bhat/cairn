// The process one code-mode program runs in (decision 0105). `codemode.mjs` starts it with an
// empty environment, sends it one job, and kills it when the run is over, however it ended.
//
// The program itself is in a worker of this process, so this thread stays free: it passes
// calls and output on, says how long the program has been idle, and watches the memory the
// whole process has. A program can make V8 give up, which ends every thread there is, and can
// start one search of a string that nothing in the process can interrupt. Here either costs
// this process, and never the host's.

import { Worker } from "node:worker_threads";

// Nothing in the process can refuse this, a thread in the middle of a search least of all.
const die = () => process.kill(process.pid, "SIGKILL");
process.on("disconnect", die);
const send = (m) => {
  if (process.connected) process.send(m, () => {});
};

process.once("message", (job) => {
  const before = process.memoryUsage.rss();
  const worker = new Worker(new URL("./codemode-worker.mjs", import.meta.url), {
    workerData: { ...job, wasm: new Uint8Array(Buffer.from(job.wasm, "base64")), cairnCodemode: 1 },
    execArgv: [],
    env: {},
    resourceLimits: { maxOldGenerationSizeMb: job.memoryMb, maxYoungGenerationSizeMb: Math.max(4, Math.min(64, Math.floor(job.memoryMb / 8))) },
    // What the loader writes of its own goes nowhere: the run's output is what it printed.
    stdout: true,
    stderr: true,
  });
  worker.stdout.resume();
  worker.stderr.resume();
  let over = false;
  const done = (result) => {
    if (over) return;
    over = true;
    send({ type: "done", done: result });
  };
  const outOfMemory = () => done({ outcome: "budget", steps: null, budget: { limit: "memory", max: job.memoryMb } });
  // The clock's: how long the program has been busy so far. Its worker's loop says when it did
  // nothing, but for work it left to other threads, hashing above all, which only the time of
  // the process shows. What this thread uses itself is far less than a fifth of one.
  let watched = false;
  let busy = 0;
  let was = { now: performance.now(), idle: 0, used: 0 };
  const count = () => {
    const { user, system } = process.cpuUsage();
    const at = { now: performance.now(), idle: worker.performance.eventLoopUtilization().idle, used: (user + system) / 1000 };
    const passed = at.now - was.now;
    const used = at.used - was.used;
    busy += Math.max(0, passed - (at.idle - was.idle), used > passed / 5 ? Math.min(passed, used) : 0);
    was = at;
  };
  const report = (id) => {
    count();
    send({ type: "report", id, busy });
  };
  // Its values and its buffers have `memoryMb` each, held by V8 and by the module's memory.
  // What it makes the process keep beyond both, bytes copied to be hashed say, is seen here.
  const most = before + (job.memoryMb * 2 + 192) * 1024 * 1024;
  setInterval(() => {
    if (process.memoryUsage.rss() > most) outOfMemory();
    if (watched) report();
  }, 20);
  process.on("message", (m) => {
    if (m.type === "watch") {
      watched = m.on;
      if (watched) report();
    } else if (m.type === "report") report(m.id);
    else worker.postMessage(m);
  });
  worker.on("message", (m) => (m.type === "done" ? done(m.done) : over || send(m)));
  worker.on("error", (e) => {
    if (e?.code === "ERR_WORKER_OUT_OF_MEMORY") outOfMemory();
    else done({ outcome: "panicked", steps: null, panic: { message: `the runner's worker stopped: ${String(e?.message ?? e).slice(0, 1000)}`, frames: [] } });
  });
  worker.on("exit", () => done({ outcome: "panicked", steps: null, panic: { message: "the runner's worker stopped before the program ended", frames: [] } }));
  send({ type: "started" });
});
