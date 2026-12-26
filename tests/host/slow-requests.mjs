// A service one of whose pages asks the database something that would take hours, in the project
// this is run in, with everything after `--` the command that is `cairn` (decision 0123,
// `crates/cairn/tests/db/limit.rs`). A statement there may run for 3 seconds.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";

const [command, ...first] = process.argv.slice(process.argv.indexOf("--") + 1);
const serve = async () => {
  const child = spawn(command, [...first, "run", "--listen", "127.0.0.1:0"], { stdio: ["ignore", "ignore", "pipe"] });
  let err = "";
  const ended = new Promise((resolve) => child.on("exit", (code, signal) => resolve(code ?? signal)));
  const port = await new Promise((resolve, reject) => {
    child.stderr.on("data", (d) => {
      err += d;
      const found = /"event":"http\.listening".*?"port":(\d+)/.exec(err);
      if (found) resolve(found[1]);
    });
    ended.then((how) => reject(new Error(`it ended before it listened (${how}): ${err}`)));
  });
  const ask = async (path, signal) => {
    const from = performance.now();
    const r = await fetch(`http://127.0.0.1:${port}${path}`, { signal });
    return { status: r.status, text: await r.text(), took: performance.now() - from };
  };
  return { child, ended, ask, said: () => err };
};
// The processes that ask a database, whichever program started them, and how busy each is.
const busy = (from) => {
  const all = execFileSync("ps", ["-Ao", "pid=,ppid=,command="], { encoding: "utf8" }).split("\n").map((l) => /^\s*(\d+)\s+(\d+)\s+(.*)$/.exec(l)).filter(Boolean);
  const under = new Set([`${from}`]);
  for (let grew = true; grew; ) {
    grew = false;
    for (const [, pid, parent] of all) if (under.has(parent) && !under.has(pid)) (grew = true), under.add(pid);
  }
  return all.filter(([, pid, , what]) => under.has(pid) && what.includes("--input-type=module")).map(([, pid]) => Number(pid));
};
const alive = (pid) => {
  try {
    return process.kill(pid, 0);
  } catch {
    return false;
  }
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const server = await serve();
try {
  // Two visitors ask it, and a hundred others something else meanwhile, saving too.
  const slow = [server.ask("/slow"), server.ask("/slow")];
  await sleep(200);
  const others = await Promise.all(Array.from({ length: 100 }, (_, i) => server.ask(i % 5 === 0 ? `/add?email=n${i}` : "/")));
  for (const r of others) assert.equal(r.status, 200, r.text);
  const longest = Math.max(...others.map((r) => r.took));
  assert.ok(longest < 2_000, `someone waited ${longest} ms`);
  for (const r of await Promise.all(slow)) {
    assert.deepEqual([r.status, r.text], [503, "too slow"]);
    assert.ok(r.took > 2_900 && r.took < 6_000, `it was stopped after ${r.took} ms`);
  }
  assert.equal((await server.ask("/")).text, "2020");
  // More requests that end in the middle of a transaction than there are processes to ask.
  for (let i = 0; i < 6; i++) {
    assert.equal((await server.ask("/breaks")).status, 500);
    const next = await server.ask("/");
    assert.equal(next.text, "2020");
    assert.ok(next.took < 1_000, `after ${i + 1} that broke, the next took ${next.took} ms`);
  }
  // Told to stop while one is asked, it waits for the answer and leaves nothing running. As a
  // terminal's Ctrl-C does, the signal goes to the processes that ask the database too.
  const last = server.ask("/slow");
  await sleep(300);
  const processes = busy(server.child.pid);
  assert.ok(processes.length > 0);
  for (const pid of processes) process.kill(pid, "SIGINT");
  server.child.kill("SIGINT");
  assert.equal((await last).status, 503);
  assert.equal(await server.ended, 0, server.said());
  for (let i = 0; processes.some(alive); i++) {
    assert.ok(i < 100, "a process outlived the server");
    await sleep(20);
  }
  console.log("ok");
} finally {
  if (server.child.exitCode === null) server.child.kill("SIGKILL");
}
