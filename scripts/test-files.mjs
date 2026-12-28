// Tries the host's half of `Std.Fs` (decision 0132) by itself, `codegen/files.mjs`, with no
// compiler and no program: each attack of docs/research/2026-12-27-files-plan.md, on the system
// this runs on.
//
//   node scripts/test-files.mjs              every test (`deno run -A`, or `bun`, as well)
//   node scripts/test-files.mjs --way after  as a system does that can only be asked afterwards
//   node scripts/test-files.mjs --defences   take each defence out in turn, and see a test fail
//
// `--from <folder>` tries the file in another folder, `--only <text>` the tests with that name.
import { execFileSync, spawn } from "node:child_process";
import * as fs from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const args = process.argv.slice(2);
const option = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);
const self = fileURLToPath(import.meta.url);
const SOURCE = resolve(import.meta.dirname, "../crates/cairn-compiler/src/codegen");
const windows = process.platform === "win32";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// A link to a folder: Windows lets anybody make a junction, and few a link.
const link = (to, at, kind = "junction") => fs.symlinkSync(to, at, windows ? kind : undefined);
// Another program, which puts a link where a folder was and the folder back, for ever.
if (option("--swap") !== undefined) {
  const [at, to] = option("--swap").split("|");
  link(to, `${at}.link`);
  // One name that leads inside and outside by turns, each put in the other's place at once.
  const flip = (where) => {
    link(where, `${at}.next`);
    move(`${at}.next`, `${at}.flip`);
  };
  const move = (a, b) => {
    for (;;) {
      try {
        return fs.renameSync(a, b);
      } catch (e) {
        // The program made one of that name while there was none.
        if (e.code === "EISDIR" || e.code === "ENOTEMPTY" || e.code === "EEXIST") {
          try {
            fs.rmSync(b, { recursive: true, force: true });
          } catch {}
        }
        // On Windows a folder can't be moved while something in it is open.
        else if (e.code !== "EPERM" && e.code !== "EBUSY" && e.code !== "EACCES") throw e;
      }
    }
  };
  // Each stays for a moment, never the same one, so that it falls anywhere in what is tried.
  const nap = new Int32Array(new SharedArrayBuffer(4));
  const stay = (ms) => Atomics.wait(nap, 0, 0, Math.random() * ms);
  console.log("begun");
  for (;;) {
    if (!windows) for (let i = 0; i < 4; i++) flip(i % 2 ? to : `${at}.home`);
    move(at, `${at}.away`);
    move(`${at}.link`, at);
    stay(1);
    move(at, `${at}.link`);
    move(`${at}.away`, at);
    stay(4);
  }
}

const { filesSystem, filesGrants, makeFiles } = await import(pathToFileURL(join(resolve(option("--from") ?? SOURCE), "files.mjs")));
const system = await filesSystem(option("--way"));

const roots = [];
// A project: `data` is what it is granted, `out` what it isn't, with a secret in it.
const project = () => {
  const root = fs.mkdtempSync(join(fs.realpathSync.native(tmpdir()), "cairn-files-"));
  roots.push(root);
  for (const d of ["data/deep", "out", "src", "empty"]) fs.mkdirSync(join(root, d), { recursive: true });
  fs.writeFileSync(join(root, "data/a.txt"), "inside");
  fs.mkdirSync(join(root, "data/deep.home"));
  fs.writeFileSync(join(root, "data/deep.home/s.txt"), "inside");
  fs.writeFileSync(join(root, "data/deep/s.txt"), "inside");
  fs.writeFileSync(join(root, "out/s.txt"), "SECRET");
  fs.writeFileSync(join(root, "cairn.toml"), "[package]\n");
  return root;
};
const opened = async (root, grants = ["Fs(./data)"], more = {}) => makeFiles(system, { grants: await filesGrants(system, grants, root, ["cairn.toml", "src"]), base: root, ...more });

const tests = [];
const test = (name, f) => tests.push([name, f]);
const show = (v) => JSON.stringify(v, (_, x) => (typeof x === "bigint" ? `${x}n` : x));
const same = (got, want, what = "") => {
  if (show(got) !== show(want)) throw new Error(`${what} gave ${show(got)}, not ${show(want)}`);
};
const yes = (v, what) => {
  if (!v) throw new Error(what);
};
const fails = async (f, name, message, what = "") => {
  let got;
  try {
    got = await (typeof f === "function" ? f() : f);
  } catch (e) {
    if (e.name !== name || !(message === undefined || message.test(e.message))) throw new Error(`${what} failed with ${e.name}: ${e.message}\n     not ${name}: ${message ?? "anything"}`);
    return e.message;
  }
  throw new Error(`${what} was let by, not refused with ${name} (gave ${show(got)?.slice(0, 80)})`);
};
const LINK = /no link in a granted folder is followed/;

// ---- What it is for ----

test("files are written, read, listed, added to and taken away", async () => {
  const root = project();
  const f = await opened(root);
  same(await f.text("data/a.txt", []), "inside");
  same(await f.text("./data/deep/../a.txt", []), "inside");
  same(await f.text(join(root, "data", "a.txt"), []), "inside");
  await f.write("data/b.txt", [], "né\n");
  same(await f.text("data/b.txt", []), "né\n");
  await f.write("data/b.txt", [], new Uint8Array([1, 0, 255]));
  same([...(await f.bytes("data/b.txt", []))], [1, 0, 255]);
  await f.append("data/log.txt", [], "one\n");
  await f.append("data/log.txt", [], "two\n");
  same(await f.text("data/log.txt", []), "one\ntwo\n");
  await f.folder("data/x/y/z", []);
  await f.folder("data/x/y/z", []);
  await f.write("data/x/y/z/c.txt", [], "");
  same(await f.text("data/x/y/z/c.txt", []), "");
  same(await f.list("data", []), ["a.txt", "b.txt", "deep.home/", "deep/", "log.txt", "x/"]);
  const [size, changed, folder] = await f.info("data/log.txt", []);
  yes(size === 8n && Math.abs(Number(changed) - Date.now()) < 60_000 && folder === 0n, `it says ${size}, ${changed}, ${folder}`);
  same([(await f.info("data", []))[2], (await f.info("data/deep", []))[2], await f.info("data/none", []), await f.info("data/none/x", [])], [1n, 1n, null, null]);
  await f.remove("data/log.txt", []);
  await fails(f.remove("data/log.txt", []), "NotFound", /^data\/log\.txt$/);
  await fails(f.remove("data/x", []), "Refused", /something in it/);
  await fails(f.remove("data", []), "Refused", /the folder this run was granted/);
  for (const at of ["data/x/y/z/c.txt", "data/x/y/z", "data/x/y", "data/x"]) await f.remove(at, []);
  await fails(f.text("data/none.txt", []), "NotFound", /^data\/none\.txt$/);
  await fails(f.text("data/deep", []), "Refused", /is a folder/);
  await fails(f.text("data/a.txt/b", []), "Refused");
  await fails(f.list("data/a.txt", []), "Refused", /isn't a folder/);
  await fails(f.folder("data/a.txt", []), "Refused", /isn't a folder/);
  await fails(f.write("data/deep", [], "x"), "Refused", /is a folder/);
  // Nothing is left of what was written beside its place.
  same(fs.readdirSync(join(root, "data")).sort(), ["a.txt", "b.txt", "deep", "deep.home"]);
});

test("a file is read a line at a time, whatever its size, and closed", async () => {
  const root = project();
  const f = await opened(root);
  const lines = async (name) => {
    const id = await f.open(name, []);
    const out = [];
    for (let got; (got = await f.lines(id)) !== null; ) out.push(...got);
    same(await f.lines(id), null);
    return out;
  };
  const many = Array.from({ length: 30_000 }, (_, i) => `é${i}`);
  await f.write("data/many.txt", [], many.join("\r\n"));
  same(await lines("data/many.txt"), many);
  for (const [text, want] of [["", []], ["\n", [""]], ["a\n\nb\n", ["a", "", "b"]], ["\ufeffa", ["a"]]]) {
    fs.writeFileSync(join(root, "data/l.txt"), text);
    same(await lines("data/l.txt"), want, JSON.stringify(text));
  }
  await f.write("data/long.txt", [], "x".repeat(1024 * 1024 + 1));
  await fails(lines("data/long.txt"), "TooLarge", /^1048576$/);
  fs.writeFileSync(join(root, "data/odd.txt"), Buffer.from([0x61, 0xff]));
  await fails(lines("data/odd.txt"), "NotText", /^data\/odd\.txt$/);
  await fails(f.text("data/odd.txt", []), "NotText");
  // One that ends in the middle of a letter.
  fs.writeFileSync(join(root, "data/cut.txt"), Buffer.from([0x61, 0xc3]));
  await fails(lines("data/cut.txt"), "NotText");
  // Left in the middle, it is closed when the run ends.
  const id = await f.open("data/many.txt", []);
  await f.lines(id);
  await f.end();
  same(await f.lines(id), null);
});

test("a save takes the old one's place whole, and keeps who may read it", async () => {
  const root = project();
  const f = await opened(root);
  const at = join(root, "data/a.txt");
  if (!windows) fs.chmodSync(at, 0o600);
  const before = fs.statSync(at).ino;
  await f.write("data/a.txt", [], "new");
  yes(windows || fs.statSync(at).ino !== before, "it was written in its place");
  yes(windows || (fs.statSync(at).mode & 0o777) === 0o600, "others may read it now");
  // Whoever reads meanwhile has the one or the other.
  const [a, b] = ["a".repeat(300_000), "b".repeat(300_000)];
  await f.write("data/a.txt", [], a);
  let over = false;
  const reads = (async () => {
    while (!over) {
      const got = await f.text("data/a.txt", []).catch((e) => (windows ? a : Promise.reject(e)));
      yes(got === a || got === b, "half of one was read");
    }
  })();
  for (let i = 0; i < 100; i++) await f.write("data/a.txt", [], i % 2 ? a : b).catch((e) => (windows && e.name === "Failed" ? undefined : Promise.reject(e)));
  over = true;
  await reads;
});

// ---- Getting out ----

test("a path that leads out of the granted folder is refused", async () => {
  const root = project();
  const f = await opened(root);
  const out = ["out/s.txt", "../x", "data/../out/s.txt", "data/../../x", "..", ".", "", "/etc/passwd", join(root, "out/s.txt"), "database.txt", "data.txt", "dat"];
  if (windows) out.push("C:\\Windows\\win.ini", "\\\\localhost\\c$\\x", "\\\\?\\C:\\Windows\\win.ini", "C:s.txt", "data\\..\\out\\s.txt");
  for (const p of out) {
    await fails(f.text(p, []), "Refused", undefined, p);
    await fails(f.write(p, [], "x"), "Refused", undefined, p);
    await fails(f.info(p, []), "Refused", undefined, p);
  }
  await fails(f.text("data/a.txt\0.png", []), "Refused", /zero character/);
  const told = await fails(f.text("out/s.txt", []), "Refused", /`Fs\.Read\(\.\/out\)`/);
  yes(!told.includes(root), "the message says where the project is");
});

test("reading and writing are granted apart", async () => {
  const root = project();
  const f = await opened(root, ["Fs.Read(./data)", "Fs.Write(./out)"]);
  same(await f.text("data/a.txt", []), "inside");
  for (const p of [() => f.write("data/a.txt", [], "x"), () => f.append("data/a.txt", [], "x"), () => f.remove("data/a.txt", []), () => f.folder("data/n", [])]) await fails(p, "Refused", /may not write/);
  await f.write("out/n.txt", [], "x");
  for (const p of [() => f.text("out/n.txt", []), () => f.bytes("out/n.txt", []), () => f.open("out/n.txt", []), () => f.list("out", []), () => f.info("out/n.txt", [])]) await fails(p, "Refused", /may not read/);
  // What to grant is said of the file's own folder, from where a grant starts, and never the lot.
  await fails(f.write("n.txt", ["data", "deep"], "x"), "Refused", /`data\/deep\/n\.txt`: its host would grant the folder with `Fs\.Write\(\.\/data\/deep\)`$/);
  await fails(f.list("out", []), "Refused", /with `Fs\.Read\(\.\/out\)`$/);
  await fails(f.text("a.txt", []), "Refused", /by folder, as in `Fs\.Read\(\.\/data\)`$/);
});

test("no link is followed, wherever it leads", async () => {
  const root = project();
  link(join(root, "out"), join(root, "data/link"));
  fs.mkdirSync(join(root, "out/sub"));
  fs.writeFileSync(join(root, "out/sub/s.txt"), "SECRET");
  link(join(root, "data/deep"), join(root, "data/near"));
  if (!windows) {
    link("../out/s.txt", join(root, "data/l.txt"));
    link("a.txt", join(root, "data/m.txt"));
    link("nothing", join(root, "data/dead.txt"));
  }
  const f = await opened(root);
  const files = ["data/link/s.txt", "data/link/sub/s.txt", "data/near/s.txt", ...(windows ? [] : ["data/l.txt", "data/m.txt", "data/dead.txt"])];
  for (const p of files) {
    await fails(f.text(p, []), "Refused", LINK, p);
    await fails(f.bytes(p, []), "Refused", LINK, p);
    await fails(f.open(p, []), "Refused", LINK, p);
    await fails(f.info(p, []), "Refused", LINK, p);
    await fails(f.append(p, [], "x"), "Refused", LINK, p);
    await fails(f.write(p, [], "x"), "Refused", LINK, p);
  }
  await fails(f.write("data/link/new.txt", [], "x"), "Refused", LINK);
  await fails(f.append("data/link/new.txt", [], "x"), "Refused", LINK);
  for (const p of ["data/link", "data/link/sub", "data/near"]) {
    await fails(f.list(p, []), "Refused", LINK, p);
    await fails(f.folder(p, []), "Refused", LINK, p);
    await fails(f.remove(p, []), "Refused", LINK, p);
  }
  await fails(f.remove("data/link/s.txt", []), "Refused", LINK);
  await fails(f.remove("data/link/sub/s.txt", []), "Refused", LINK);
  await fails(f.write("data/link/sub/new.txt", [], "x"), "Refused", LINK);
  await fails(f.folder("data/link/n", []), "Refused", LINK);
  same(await f.list("data", []), ["a.txt", "deep.home/", "deep/"]);
  same([fs.readdirSync(join(root, "out")).sort(), fs.readdirSync(join(root, "out/sub"))], [["s.txt", "sub"], ["s.txt"]]);
  for (const p of ["out/s.txt", "out/sub/s.txt"]) same(fs.readFileSync(join(root, p), "utf8"), "SECRET");
  same(fs.readFileSync(join(root, "data/deep/s.txt"), "utf8"), "inside");
  // The granted folder may be one itself: whoever granted it said so.
  const g = await opened(root, ["Fs.Read(./data/near)"]);
  same(await g.text("data/near/s.txt", []), "inside");
});

// Another program swaps a folder for a link all the while.
const swapped = async (root, ms, f) => {
  const child = spawn(process.execPath, [...(typeof Deno === "undefined" ? [] : ["run", "-A"]), self, "--swap", `${join(root, "data/deep")}|${join(root, "out")}`], { stdio: ["ignore", "pipe", "inherit"] });
  await new Promise((r) => child.stdout.once("data", r));
  const until = Date.now() + ms;
  let n = 0;
  try {
    for (; Date.now() < until; n++) await f(n);
  } finally {
    child.kill("SIGKILL");
    await new Promise((r) => (child.exitCode !== null || child.signalCode !== null ? r() : child.on("exit", r)));
  }
  return n;
};
const allowed = (e) => {
  if (!["NotFound", "Refused", "Failed"].includes(e.name)) throw e;
};

test("a folder swapped for a link while it is read gives nothing from outside", async () => {
  const root = project();
  // That there is something to catch: a program that looks first, and opens what it saw.
  let fooled = 0;
  const at = join(root, "data/deep.flip/s.txt");
  await swapped(root, 1_500, async () => {
    try {
      if ((await fs.promises.realpath(at)).startsWith(join(root, "data")) && (await fs.promises.readFile(at, "utf8")) === "SECRET") fooled++;
    } catch {}
  });
  const other = project();
  const f = await opened(other);
  let good = 0;
  let names = 0;
  const n = await swapped(other, 3_000, async (i) => {
    if (!windows) yes((await f.text("data/deep.flip/s.txt", []).catch(allowed)) === undefined, "a link was followed");
    if (i % 2) {
      const got = await f.text("data/deep/s.txt", []).catch(allowed);
      yes(got === undefined || got === "inside", `it read ${got}`);
      if (got) good++;
    } else {
      const got = await f.list("data/deep", []).catch(allowed);
      if (got?.length) names++;
    }
  });
  console.log(`     looked first, then opened: fooled ${fooled} times. This: ${n} tries, ${good} read what is inside, ${names} listed, none got out`);
  yes(fooled > 0 || windows, "nothing was there to catch: the look-first program was never fooled");
  yes(good > 0, "it never read anything");
});

test("a folder swapped for a link while it is written to has nothing written outside", async () => {
  const root = project();
  const f = await opened(root);
  let good = 0;
  const n = await swapped(root, 3_000, async (i) => {
    const done = () => good++;
    await f.write(`data/deep/w${i % 5}.txt`, [], "written").then(done, allowed);
    await f.append(`data/deep/x${i % 5}.txt`, [], "written").then(done, allowed);
  });
  const out = fs.readdirSync(join(root, "out"));
  const held = out.filter((name) => name !== "s.txt" && fs.statSync(join(root, "out", name)).size > 0);
  console.log(`     ${n} tries, ${good} saves made inside, ${out.length - 1} empty files made outside`);
  same(held, [], "outside there is now");
  same(fs.readFileSync(join(root, "out/s.txt"), "utf8"), "SECRET");
  yes(system.way === "after" || out.length === 1, `an empty file was made outside: ${out}`);
  yes(good > 0, "it never wrote anything");
});

test("a folder swapped for a link has nothing made or taken away outside", async () => {
  const root = project();
  const f = await opened(root);
  let good = 0;
  let lost = 0;
  const secret = join(root, "out/s.txt");
  const n = await swapped(root, 3_000, async () => {
    const done = () => good++;
    // Both folders have one of that name.
    await f.write("data/deep/s.txt", [], "inside").catch(allowed);
    await f.remove("data/deep/s.txt", []).then(done, allowed);
    await f.folder("data/deep/n", []).then(done, allowed);
    await f.remove("data/deep/n", []).then(done, allowed);
    if (!fs.existsSync(secret)) lost++, fs.writeFileSync(secret, "SECRET");
  });
  const out = fs.readdirSync(join(root, "out")).filter((name) => name !== "s.txt");
  console.log(`     ${n} tries, ${good} done inside, ${lost} files taken away outside, ${out.length} folders made there`);
  yes(system.way === "after" || (lost === 0 && out.length === 0), "something outside was changed");
  yes(good > 0, "nothing was ever done");
});

test("what isn't a file is refused at once, and never waited for", async () => {
  if (windows) return;
  const root = project();
  execFileSync("mkfifo", [join(root, "data/pipe")]);
  const f = await opened(root);
  const from = Date.now();
  for (const p of [() => f.text("data/pipe", []), () => f.open("data/pipe", []), () => f.info("data/pipe", []), () => f.append("data/pipe", [], "x"), () => f.write("data/pipe", [], "x"), () => f.remove("data/pipe", [])]) await fails(p, "Refused", /isn't a file/);
  yes(Date.now() - from < 1_000, "it waited for the pipe");
  same(await f.list("data", []), ["a.txt", "deep.home/", "deep/"]);
  const dev = await opened(root, ["Fs.Read(/dev)"]);
  await fails(dev.text("/dev/zero", []), "Refused", /isn't a file/);
});

test("a name that starts with a dot is reached only where the grant names it", async () => {
  const root = project();
  fs.mkdirSync(join(root, "data/.git"));
  for (const p of [".env", ".git/config"]) fs.writeFileSync(join(root, "data", p), "KEY=1");
  const f = await opened(root);
  for (const p of ["data/.env", "data/.git/config", "data/.new", "data/deep/../.env"]) {
    await fails(f.text(p, []), "Refused", /starts with a dot/, p);
    await fails(f.write(p, [], "x"), "Refused", /starts with a dot/, p);
  }
  same(await f.list("data", []), ["a.txt", "deep.home/", "deep/"]);
  const g = await opened(root, ["Fs.Read(./data)", "Fs.Read(./data/.git)"]);
  same(await g.text("data/.git/config", []), "KEY=1");
  await fails(g.text("data/.env", []), "Refused", /starts with a dot/);
});

test("a run can't be let write to what decides its next run", async () => {
  const root = project();
  for (const g of ["Fs(.)", "Fs.Write(..)", "Fs.Write(./src)", "Fs(./src/deep)"]) {
    fs.mkdirSync(join(root, "src/deep"), { recursive: true });
    await fails(opened(root, [g]), "Refused", /could change its own next run/, g);
  }
  // Under another spelling, on a disk that takes it for the same folder.
  if (fs.existsSync(join(root, "SRC"))) await fails(opened(root, ["Fs(./SRC)"]), "Refused", /could change its own next run/);
  // What it has no way to reach there decides nothing.
  fs.mkdirSync(join(root, "data/.hidden"));
  fs.writeFileSync(join(root, "data/.hidden/run.mjs"), "");
  await filesGrants(system, ["Fs(./data)"], root, ["data/.hidden/run.mjs", "none.toml"]);
  await fails(filesGrants(system, ["Fs(./data/.hidden)"], root, ["data/.hidden/run.mjs"]), "Refused", /could change its own next run/);
  link(root, join(root, "data/deep/up"));
  await fails(opened(root, ["Fs(./data/deep/up)"]), "Refused", /could change its own next run/);
  // And by a link into the middle of it, from a folder that decides nothing.
  link(join(root, "src/deep"), join(root, "data/deep/down"));
  await fails(opened(root, ["Fs(./data/deep/down)"]), "Refused", /could change its own next run/);
  await opened(root, ["Fs.Read(.)", "Fs(./data)"]);
  await fails(opened(root, ["Fs(./none)"]), "Refused", /there is no folder/);
  await fails(opened(root, ["Fs(./data/a.txt)"]), "Refused", /names a file/);
});

test("the project's database isn't reached, by its name or by another", async () => {
  const root = project();
  const db = join(root, "data/app.db");
  for (const p of [db, `${db}-wal`]) fs.writeFileSync(p, "rows");
  fs.linkSync(db, join(root, "data/other.txt"));
  const f = await opened(root, undefined, { kept: [db] });
  const names = ["data/app.db", "data/app.db-wal", "data/app.db-journal", "data/other.txt"];
  for (const p of names) {
    await fails(f.text(p, []), "Refused", /only `Std\.Db` reaches/, p);
    await fails(f.write(p, [], "x"), "Refused", /only `Std\.Db` reaches/, p);
    await fails(f.append(p, [], "x"), "Refused", /only `Std\.Db` reaches/, p);
    await fails(f.remove(p, []), "Refused", /only `Std\.Db` reaches/, p);
  }
  // On a disk that takes `APP.DB` for the same file.
  for (const p of ["data/APP.DB", "data/APP.DB-WAL"]) await fails(f.text(p, []), "Refused", /only `Std\.Db` reaches/, p);
  same(fs.readFileSync(db, "utf8"), "rows");
});

test("a program's own folder holds what is asked for in it", async () => {
  const root = project();
  const f = await opened(root);
  const deep = ["data/deep"];
  same(await f.text("s.txt", deep), "inside");
  for (const p of ["../a.txt", "../../out/s.txt", join(root, "data/a.txt"), "x/../../a.txt"]) await fails(f.text(p, deep), "Refused", /is outside/, p);
  for (const p of ["..", "../deep.home", join(root, "data/deep.home")]) await fails(f.text("s.txt", [...deep, p]), "Refused", /is outside/, p);
  same(await f.text("deep/s.txt", ["data", "."]), "inside");
  // An empty name is no folder: it would be everything the program was granted.
  for (const at of [[""], ["data", ""], ["data\0", "deep"]]) await fails(f.text("data/a.txt", at), "Refused", /empty path|zero character/, show(at));
  // It gives nothing that wasn't granted.
  await fails(f.text("s.txt", ["out"]), "Refused", /may not read/);
  same(await f.list(".", deep), ["s.txt"]);
});

test("what is too large isn't read, and what grows is stopped", async () => {
  const root = project();
  const f = await opened(root, undefined, { most: 1000 });
  fs.writeFileSync(join(root, "data/big.txt"), "x".repeat(1001));
  await fails(f.text("data/big.txt", []), "TooLarge", /^1000$/);
  await fails(f.write("data/b.txt", [], "é".repeat(501)), "TooLarge", /^1000$/);
  yes(!fs.existsSync(join(root, "data/b.txt")), "it was written");
  if (process.platform === "linux") {
    // It says it holds nothing, and has more than this.
    const p = await opened(root, ["Fs.Read(/proc/self)"], { most: 100 });
    await fails(p.text("/proc/self/status", []), "TooLarge");
  }
});

test("Windows's other ways to spell a file are refused", async () => {
  const root = project();
  fs.writeFileSync(join(root, "data/.env"), "KEY=1");
  // The same rules on any system, so that they are tried on each.
  const w = makeFiles({ ...system, windows: true }, { grants: await filesGrants(system, ["Fs(./data)"], root), base: root });
  for (const p of ["NUL", "nul.txt", "COM1", "com1.log", "a.txt:hidden", "a.txt.", "a.txt ", "ENV~1", "CONIN$", "LPT\u00b9", "a|b", "a?"]) await fails(w.text(`data/${p}`, []), "Refused", undefined, p);
  same(await w.text("data/a.txt", []), "inside");
});

const clean = () => {
  for (const r of roots) fs.rmSync(r, { recursive: true, force: true, maxRetries: 5 });
};

// ---- Each defence, taken out ----

const cut = (name, from, to) => ({ name, from, to });
const DEFENCES = {
  "a path that leads out of the granted folder is refused": [
    cut("a path has to be in a granted folder", "!filesUnder(path, g.asked, full)) continue;", "false) continue;"),
    cut("one beside it isn't in it", 'from !== ".." && !from.startsWith(`..${path.sep}`)', "true"),
    cut("no zero character", 'if (part.includes("\\0")) throw refused("a path can\'t hold a zero character");', ""),
  ],
  "reading and writing are granted apart": [cut("each asks for its own", "!(writes ? g.writes : g.reads) || ", "")],
  "no link is followed, wherever it leads": [
    cut("the system is told not to follow one", 'never: (way === "number" ? 0x20000000 : (c.O_NOFOLLOW ?? 0)) |', "never:"),
    cut("the whole way is held, not its end", 'way === "number" ? 0x20000000 : (c.O_NOFOLLOW ?? 0)', "c.O_NOFOLLOW ?? 0"),
    cut("one in the place of a save is seen", "if (s.isSymbolicLink()) throw linked(p.name);", ""),
  ],
  "what isn't a file is refused at once, and never waited for": [
    cut("nothing is waited for", "| (c.O_NONBLOCK ?? 0)", ""),
    cut("only a file is read", "if (!s.isFile()) throw refused(`\\`${p.name}\\` isn't a file`);", ""),
  ],
  "a name that starts with a dot is reached only where the grant names it": [
    cut("such a name is seen", 'parts.some((p) => p.startsWith("."))', "false"),
    cut("and isn't listed", 'e.name.startsWith(".") || ', ""),
  ],
  "a run can't be let write to what decides its next run": [
    cut("a folder that holds the program", "holds.has(await number(found)) || ", ""),
    cut("a folder in the program's", "|| (await above(found, false)).some((n) => held.has(n))", ""),
    cut("by its real place", "found = await fs.realpath(asked);", "found = asked;"),
  ],
  "the project's database isn't reached, by its name or by another": [
    cut("its name, and what SQLite keeps beside it", "if (kept.some((k) => at.startsWith(filesFold(k))))", "if (false)"),
    cut("another name of the same file", "if (other !== null && same(other, s))", "if (false)"),
    cut("however it is written", "const filesFold = (p) => p.normalize(\"NFC\").toLowerCase();", "const filesFold = (p) => p;"),
  ],
  "a program's own folder holds what is asked for in it": [
    cut("a path stays in it", "if (i > 0 && !filesUnder(path, from, full)) throw", "if (false) throw"),
    cut("no name is empty", 'if (part === "") throw refused("an empty path names no file or folder");', ""),
  ],
  "what is too large isn't read, and what grows is stopped": [
    cut("while it is read, whatever it says it holds", "if (n > most) throw", "if (false) throw"),
    cut("before it is written", "if (bytes.length > most) throw", "if (false) throw"),
  ],
  "Windows's other ways to spell a file are refused": [cut("they are looked for", "if (windows && parts.some(filesOdd))", "if (false)")],
  "a save takes the old one's place whole, and keeps who may read it": [
    cut("it is written beside its place", "const h = await open(folder, part, p, MAKE, mode);", "const h = await fs.open(folder.of(last(p)), \"w\"); await fs.writeFile(folder.of(part), bytes);"),
    cut("who may read it is kept", "const mode = was === null ? 0o666 : Number(was.mode & 0o777n);", "const mode = 0o666;"),
  ],
  "a file is read a line at a time, whatever its size, and closed": [
    cut("a line has an end", "if (r.rest.length > FILES_LINE || got.some((l) => l.length > FILES_LINE)) throw", "if (false) throw"),
    cut("half a letter is no text", "{ stream: !r.done }", "{ stream: true }"),
    cut("the run's end closes it", "for (const id of [...readers.keys()]) await does.close(id);", ""),
  ],
};
// Which can only be seen to be missing on some systems.
const ONLY = { "while it is read, whatever it says it holds": process.platform === "linux", "the whole way is held, not its end": process.platform === "darwin" };

const defences = async () => {
  const src = fs.readFileSync(join(SOURCE, "files.mjs"), "utf8");
  const all = Object.entries(DEFENCES).flatMap(([by, list]) => list.map((d) => ({ ...d, by }))).filter((d) => ONLY[d.name] ?? true);
  const lost = all.filter((d) => src.split(d.from).length !== 2).map((d) => `"${d.name}": its code is in ${src.split(d.from).length - 1} places`);
  if (lost.length > 0) throw new Error(lost.join("\n"));
  let kept = 0;
  let next = 0;
  const some = async () => {
    while (next < all.length) {
      const d = all[next++];
      const dir = fs.mkdtempSync(join(fs.realpathSync.native(tmpdir()), "cairn-files-"));
      roots.push(dir);
      fs.writeFileSync(join(dir, "files.mjs"), src.replace(d.from, () => d.to));
      const child = spawn(process.execPath, [self, "--from", dir, "--only", d.by], { stdio: "ignore", env: { ...process.env, TMPDIR: dir } });
      const slow = setTimeout(() => child.kill("SIGKILL"), 15_000);
      const code = await new Promise((r) => child.on("exit", (c) => r(c)));
      clearTimeout(slow);
      if (code === 0) kept++;
      console.log(code === 0 ? `STILL PASSES without: ${d.name}` : `ok: without "${d.name}", "${d.by}" ${code === null ? "hangs" : "fails"}`);
    }
  };
  await Promise.all([some(), some(), some()]);
  console.log(kept === 0 ? `\nok: each of ${all.length} defences is needed by its test` : `\n${kept} can be taken out unseen.`);
  return kept === 0 ? 0 : 1;
};

let code = 0;
if (args.includes("--defences")) code = await defences();
else {
  const only = option("--only");
  let bad = 0;
  const run = tests.filter(([name]) => only === undefined || name.includes(only));
  for (const [name, f] of run) {
    try {
      await f();
    } catch (e) {
      bad++;
      console.log(`not ok: ${name}\n     ${e.stack}`);
    }
  }
  console.log(bad === 0 ? `ok: ${run.length} tests, asked the \`${system.way}\` way on ${process.platform}` : `${bad} of ${run.length} failed, asked the \`${system.way}\` way on ${process.platform}`);
  code = bad === 0 ? 0 : 1;
}
await sleep(50);
clean();
process.exit(code);
