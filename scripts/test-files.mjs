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
import { basename, join, resolve } from "node:path";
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

// The loader has the list that each module puts what holds a package in (decision 0146).
globalThis.HOLDS = {};
const { filesSystem, filesGrants, filesImported, makeFiles, filesReady } = await import(pathToFileURL(join(resolve(option("--from") ?? SOURCE), "files.mjs")));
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
  let ids = 0;
  const lines = async (name) => {
    const id = ++ids;
    await f.open(name, [], id);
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
  const id = ++ids;
  await f.open("data/many.txt", [], id);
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
  // The granted folder may be one itself, to another folder beside it.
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
  // A folder has a size of its own on Linux, so it's the files that are asked, wherever they are.
  const held = fs.readdirSync(join(root, "out"), { recursive: true }).filter((name) => {
    const s = fs.statSync(join(root, "out", name));
    return name !== "s.txt" && s.isFile() && s.size > 0;
  });
  console.log(`     ${n} tries, ${good} saves made inside, ${out.length - 1} empty files or folders made outside`);
  same(held, [], "outside there is now");
  same(fs.readFileSync(join(root, "out/s.txt"), "utf8"), "SECRET");
  yes(system.way === "after" || out.length === 1, `something empty was made outside: ${out}`);
  yes(good > 0, "it never wrote anything");
});

test("a file that is saved again while it is looked at is looked at again", async () => {
  const root = project();
  const at = join(root, "data/a.txt");
  const sys = await filesSystem("after");
  let gone = 1;
  const realpath = async (p, ...more) => {
    if (p === at && gone-- > 0) throw Object.assign(new Error("no such file"), { code: "ENOENT" });
    return await sys.fs.realpath(p, ...more);
  };
  const f = makeFiles({ ...sys, fs: { ...sys.fs, realpath } }, { grants: await filesGrants(sys, ["Fs(./data)"], root, ["cairn.toml", "src"]), base: root });
  same(await f.text("data/a.txt", []), "inside");
  yes(gone < 0, "it was looked at once");
  // One that isn't there at all is still said not to be.
  await fails(f.text("data/none.txt", []), "NotFound", /^data\/none\.txt$/);
});

test("a folder swapped between two looks at what was opened gives nothing from outside", async () => {
  for (const sys of windows ? [system] : [system, await filesSystem("after")]) {
    const root = project();
    const [at, away, out] = [join(root, "data/deep"), join(root, "data/deep.away"), join(root, "out")];
    fs.writeFileSync(join(out, "empty.txt"), "");
    fs.writeFileSync(join(at, "empty.txt"), "");
    for (const [d, n] of [[at, "inside"], [out, "SECRET"]]) fs.mkdirSync(join(d, "sub")), fs.writeFileSync(join(d, "sub", n), "");
    let swapped = false;
    const swap = (to) => {
      if (swapped === to) return;
      if (to) fs.renameSync(at, away), link(out, at);
      else fs.unlinkSync(at), fs.renameSync(away, at);
      swapped = to;
    };
    // The link is there when the file is opened, gone when the way to it is asked for, and
    // there again when the file is. Then the folder is back.
    let asked;
    const times = (name, before, after) => async (p, ...more) => {
      const now = p === asked;
      if (now) swap(before);
      try {
        return await sys.fs[name](p, ...more);
      } finally {
        if (now && after) (asked = undefined), swap(false);
      }
    };
    const tricky = { ...sys, fs: { ...sys.fs, open: times("open", true), realpath: times("realpath", false), lstat: times("lstat", true, true) } };
    const f = makeFiles(tricky, { grants: await filesGrants(sys, ["Fs(./data)"], root, ["cairn.toml", "src"]), base: root });
    for (const [name, call, ends] of [
      ["s.txt", (p) => f.text(p, []), "inside"],
      ["sub", (p) => f.list(p, []), ["inside"]],
      ["empty.txt", (p) => f.append(p, [], "written"), undefined],
    ]) {
      asked = join(at, name);
      const got = await call(`data/deep/${name}`).catch((e) => (allowed(e), "refused"));
      yes(sys.way !== "after" || asked === undefined, `${name}: nothing was swapped`);
      asked = undefined;
      swap(false);
      if (got !== "refused") same(got, ends, `${name}, asked the \`${sys.way}\` way,`);
    }
    same(fs.readFileSync(join(out, "empty.txt"), "utf8"), "", `outside, asked the \`${sys.way}\` way, there is now`);
    same(fs.readFileSync(join(out, "s.txt"), "utf8"), "SECRET");
  }
});

test("a folder swapped between the two names a save is given has nothing put outside", async () => {
  for (const sys of windows ? [system] : [system, await filesSystem("after")]) {
    const root = project();
    const [at, away, out] = [join(root, "data/deep"), join(root, "data/deep.away"), join(root, "out")];
    let swaps = 0;
    // As a system does it: where the first name leads is settled, and then where the second does.
    const rename = async (from, to) => {
      try {
        fs.renameSync(at, away);
      } catch (e) {
        // Windows moves no folder while a file in it is open.
        if (!windows) throw e;
        return await sys.fs.rename(from, to);
      }
      swaps++;
      link(out, at);
      try {
        await sys.fs.rename(from.replace(at, away), to);
      } finally {
        fs.unlinkSync(at);
        fs.renameSync(away, at);
      }
    };
    const f = makeFiles({ ...sys, fs: { ...sys.fs, rename } }, { grants: await filesGrants(sys, ["Fs(./data)"], root, ["cairn.toml", "src"]), base: root });
    // A name that is outside too, and one that isn't.
    for (const n of ["s.txt", "new.txt"]) await f.write(`data/deep/${n}`, [], "written").catch(allowed);
    yes(windows || swaps === 2, `it was swapped ${swaps} times`);
    same(fs.readdirSync(out), ["s.txt"], `outside, asked the \`${sys.way}\` way, there is now`);
    same(fs.readFileSync(join(out, "s.txt"), "utf8"), "SECRET");
    // And a save that nobody disturbs leaves nothing beside it.
    const g = makeFiles(sys, { grants: await filesGrants(sys, ["Fs(./data)"], root, ["cairn.toml", "src"]), base: root });
    await g.write("data/deep/s.txt", [], "saved");
    same(fs.readFileSync(join(at, "s.txt"), "utf8"), "saved");
    await g.write("data/a.txt", [], "saved");
    same(fs.readdirSync(join(root, "data")).sort(), ["a.txt", "deep", "deep.home"]);
  }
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
  // HFS+ and exFAT pass over characters that show nothing: to them these are `.env` as well.
  for (const p of ["data/\u200c.env", "data/\ufeff.git/config", "data/\u200b\u2060.env", "data/\u0001.env"]) await fails(f.text(p, []), "Refused", /starts with a dot|isn't a name a file has on Windows/, p);
  if (!windows) {
    fs.writeFileSync(join(root, "data/\u200c.seen"), "");
    same(await f.list("data", []), ["a.txt", "deep.home/", "deep/"]);
  }
  await f.write("data/\u2764\ufe0f.txt", [], "an ordinary name");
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
  for (const g of ["Fs()", "Fs.Read(./data"]) await fails(opened(root, [g]), "Refused", /names no folder/, g);
  // What a person has on a Mac is on a disk of its own, which has a place of its own too.
  if (process.platform === "darwin") for (const g of ["/System/Volumes/Data", "/System/Volumes", "/System", `/System/Volumes/Data${root}`]) await fails(opened(root, [`Fs(${g})`]), "Refused", /could change its own next run/, g);
});

// A run as its loader begins one, which finds for itself what else is the program's.
const ready = async (folder, grants, given = {}, database) => {
  const mine = join(folder, "built", "a.mjs");
  const got = await filesReady(grants, { folder, ...given }, database, pathToFileURL(mine).href);
  return makeFiles(system, got.given);
};

test("a run's trace is no file in a folder the program was granted", async () => {
  const root = project();
  fs.mkdirSync(join(root, "logs"));
  const NO = /no program reads or writes its own: name a file outside it, or one whose name starts with a dot/;
  // Whether or not it is there yet.
  for (const at of ["data/calls.jsonl", "data/deep/calls.jsonl", "data/a.txt"]) {
    for (const grant of ["Fs(./data)", "Fs.Read(./data)", "Fs.Write(./data)", "Fs.Read(.)"]) await fails(ready(root, ["Fs.Read(./logs)", grant].slice(grant === "Fs.Read(.)" ? 1 : 0), { trace: join(root, at) }), "Refused", NO, `${grant}, ${at}`);
  }
  for (const at of ["calls.jsonl", "logs/calls.jsonl", "data-calls.jsonl", "data/.calls.jsonl", "data/.traces/calls.jsonl"]) await ready(root, ["Fs(./data)"], { trace: join(root, at) });
  if (process.platform === "win32") return;
  // By another way there.
  fs.symlinkSync("../data", join(root, "logs/there"));
  await fails(ready(root, ["Fs(./data)"], { trace: join(root, "logs/there/calls.jsonl") }), "Refused", NO, "through a link");
  fs.symlinkSync("../data/a.txt", join(root, "logs/a.jsonl"));
  await fails(ready(root, ["Fs(./data)"], { trace: join(root, "logs/a.jsonl") }), "Refused", NO, "a link to it");
  fs.symlinkSync("../data/new.jsonl", join(root, "logs/b.jsonl"));
  fs.symlinkSync("b.jsonl", join(root, "logs/c.jsonl"));
  for (const at of ["b", "c"]) await fails(ready(root, ["Fs(./data)"], { trace: join(root, `logs/${at}.jsonl`) }), "Refused", NO, `${at}, a link to what isn't there yet`);
  // `..` goes up from where a link led, whatever the path reads like.
  fs.symlinkSync("../data/deep", join(root, "logs/deep"));
  await fails(ready(root, ["Fs(./data)"], { trace: `${root}/logs/deep/../calls.jsonl` }), "Refused", NO, "up from a link");
  await ready(root, ["Fs(./data/deep)", "Fs(./logs)"], { trace: `${root}/logs/deep/../calls.jsonl` });
  // One that leads round and round is nobody's file.
  fs.symlinkSync("round.jsonl", join(root, "logs/round.jsonl"));
  await ready(root, ["Fs(./data)"], { trace: join(root, "logs/round.jsonl") });
  // A name of the folder's that says nothing of its other one.
  if (process.platform === "darwin") {
    for (const d of ["data", "data/deep"]) {
      const { dev, ino } = fs.statSync(join(root, d));
      await fails(ready(root, ["Fs(./data)"], { trace: `/.vol/${dev}/${ino}/calls.jsonl` }), "Refused", NO, `${d}, by its number`);
    }
    await fails(ready(root, ["Fs(./data)"], { trace: `/System/Volumes/Data${fs.realpathSync(root)}/data/calls.jsonl` }), "Refused", NO, "by the disk's own path");
  }
  // And one file with two names.
  fs.writeFileSync(join(root, "logs/two.jsonl"), "");
  await ready(root, ["Fs(./data)"], { trace: join(root, "logs/two.jsonl") });
  fs.linkSync(join(root, "logs/two.jsonl"), join(root, "data/two.jsonl"));
  await fails(ready(root, ["Fs(./data)"], { trace: join(root, "logs/two.jsonl") }), "Refused", /is a file with a second name/);
  await ready(root, [], { trace: join(root, "logs/two.jsonl") });
});

test("a project's own parts are found, whoever starts the program and from where", async () => {
  const root = project();
  for (const d of ["db", "tests", "tools"]) fs.mkdirSync(join(root, d));
  const NEXT = /could change its own next run/;
  for (const part of ["db", "tests", "src", "."]) {
    await fails(ready(root, [`Fs(./${part})`]), "Refused", NEXT, part);
    // By a script of its own folder, which names no project.
    await fails(ready(join(root, "tools"), [`Fs(../${part})`]), "Refused", NEXT, part);
  }
  // Or from outside it.
  await fails(ready(join(root, "out"), [`Fs(${join(root, "db")})`]), "Refused", NEXT);
  const beside = project();
  fs.rmSync(join(beside, "cairn.toml"));
  await fails(ready(beside, [`Fs(${join(root, "db")})`]), "Refused", NEXT);
  await ready(root, ["Fs(./data)", "Fs.Read(./db)"]);
  // With no project there, a folder of such a name is only a folder.
  fs.rmSync(join(root, "cairn.toml"));
  await ready(root, ["Fs(./db)"]);
});

test("the JavaScript a project's settings name is the project's", async () => {
  const root = project();
  for (const d of ["js", "js/lib", "tools"]) fs.mkdirSync(join(root, d));
  fs.writeFileSync(join(root, "js/host.mjs"), 'export * from "./lib/a.mjs";\n');
  fs.writeFileSync(join(root, "js/lib/a.mjs"), "");
  fs.writeFileSync(join(root, "cairn.toml"), '[package]\nname = "a"\n\n[modules]\n"host" = "./js/host.mjs"\nother = { npm = "x" }\n');
  // Handed to a script of the project, which binds none of it.
  for (const g of ["js", "js/lib"]) await fails(ready(join(root, "tools"), [`Fs.Write(../${g})`]), "Refused", /could change its own next run/, g);
  await ready(join(root, "tools"), ["Fs.Write(../data)"]);
});

test("the project a loader is in is found by the loader", async () => {
  const root = project();
  const away = project();
  fs.writeFileSync(join(root, "data/real.db"), "rows");
  fs.writeFileSync(join(root, "cairn.toml"), '[database]\nfile = "data/real.db"\n');
  fs.rmSync(join(away, "cairn.toml"));
  // It is started from elsewhere, and granted a folder that has the project in it.
  const { given } = await filesReady([`Fs.Read(${join(root, "..")})`], { folder: away }, undefined, pathToFileURL(join(root, "built/a.mjs")).href);
  await fails(makeFiles(system, given).text(join(root, "data/real.db"), []), "Refused", /only `Std\.Db` reaches/);
  // One that came from no file is in no project.
  await filesReady(["Fs(./data)"], { folder: pathToFileURL(away).href }, undefined, "data:text/javascript,");
});

test("the JavaScript a program is handed is held where an import would find it", async () => {
  const root = project();
  const dirs = ["js", "js/lib", "js/my lib", "js/dave's", "js/conf", "js/free"];
  for (const d of dirs) fs.mkdirSync(join(root, d));
  fs.writeFileSync(join(root, "js/conf/c.json"), "{}");
  const handed = async (text, g) => {
    fs.writeFileSync(join(root, "js/host.mjs"), text);
    return await ready(root, [`Fs(./js/${g})`], { program: ["js/host.mjs"] });
  };
  for (const [text, g] of [
    // One that isn't there yet, and one in a folder that isn't.
    ['await import("./lib/settings.mjs").catch(() => {});', "lib"],
    ['await import("./lib/new/settings.mjs").catch(() => {});', "lib"],
    // `require` would take a `c.js` first.
    ['require("./conf/c")', "conf"],
    // As an address, and as a path.
    ['import "./my%20lib/a.mjs";', "my lib"],
    ['import "./lib/a.mjs?v=2";', "lib"],
    ['new Worker("./lib/a.mjs?v=2")', "lib"],
    [`import "${pathToFileURL(join(root, "js/lib/a.mjs"))}";`, "lib"],
    [`require(${JSON.stringify(join(root, "js/lib/a.js").replaceAll("\\", "/"))})`, "lib"],
    [`import "./dave's/a.mjs";`, "dave's"],
  ]) {
    await fails(handed(text, g), "Refused", /could change its own next run/, text);
    await handed(text, "free");
  }
  // Asked for by other words, with a comment on the way, or under a name of its own.
  const made = 'import { createRequire } from "node:module";\n';
  for (const text of [
    'import(\n  // there or not\n  "./lib/a.mjs");',
    'require(/* a */ /* b */ "./lib/a");',
    'require.resolve("./lib/a");',
    'import.meta.resolve("./lib/a");',
    `${made}const load = createRequire(import.meta.url);\nload("./lib/a");`,
    `${made}createRequire(import.meta.url)("./lib/a");`,
    'new Worker(new URL("lib/a.mjs", import.meta.url));',
    `import "FILE${pathToFileURL(join(root, "js/lib/a.mjs")).href.slice(4)}";`,
    "import './l\\x69b/a.mjs';",
    // As Windows writes one.
    ...(windows ? [`require(${JSON.stringify(join(root, "js\\lib\\a.js"))});`, 'require("..\\\\js\\\\lib\\\\a");'] : []),
  ]) {
    await fails(handed(text, "lib"), "Refused", /write what `js.host\.mjs` runs, which names `/, text);
    await handed(text, "free");
  }
  // A worker's is found from where the process was started, which isn't where the JavaScript is.
  const from = process.cwd();
  process.chdir(root);
  try {
    await fails(handed('new Worker("./js/lib/a.mjs");', "lib"), "Refused", /could change its own next run/, "a worker");
  } finally {
    process.chdir(from);
  }
  // A path to what isn't code is where its data is, and is no part of it.
  await handed('readFileSync("./lib/rows.csv"); readdirSync("./lib"); new URL("./lib/rows.csv", import.meta.url);', "lib");
  // What a package says is its first file, which asks for another.
  fs.mkdirSync(join(root, "js/tool/src"), { recursive: true });
  fs.writeFileSync(join(root, "js/tool/package.json"), '{ "main": "./src/a.js" }');
  fs.writeFileSync(join(root, "js/tool/src/a.js"), 'require("../../lib/b");');
  await fails(handed('require("./tool");', "lib"), "Refused", /`js.tool.src.a\.js` runs, which names `\.\.\/\.\.\/lib\/b`/);
  // Links to what isn't there yet, a file and a folder: it would be made where they lead.
  if (!windows) {
    fs.symlinkSync("../lib/late.mjs", join(root, "js/conf/late.mjs"));
    fs.symlinkSync("../lib/late", join(root, "js/conf/late"));
    for (const text of ['import "./conf/late.mjs";', 'import "./conf/late/a.mjs";']) await fails(handed(text, "lib"), "Refused", /could change its own next run/, text);
  }
  // What can't be written there by this program isn't held.
  await handed('await import("./lib/.kept/a.mjs").catch(() => {});', "lib");
  // A long run of spaces is no import, and takes no time.
  const began = performance.now();
  await handed(`from${" ".repeat(200_000)}x`, "free");
  if (performance.now() - began > 2000) throw new Error("a run of spaces took over two seconds");
});

test("thousands of files may be named, and each folder is read once", async () => {
  const root = project();
  fs.mkdirSync(join(root, "js/lib"), { recursive: true });
  for (let i = 0; i < 50; i++) fs.writeFileSync(join(root, `js/lib/x${i}.js`), "");
  fs.writeFileSync(join(root, "js/host.mjs"), Array.from({ length: 5000 }, (_, i) => `import "./lib/x${i}.js";`).join("\n"));
  let calls = 0;
  const counted = { ...system, fs: new Proxy(system.fs, { get: (of, name) => (calls++, of[name]) }) };
  const { programs, places, by } = await filesImported(counted, [join(root, "js/host.mjs")]);
  // Two for each file there is, to look at what it imports.
  if (calls > 200) throw new Error(`the disk was asked ${calls} times`);
  await fails(filesGrants(counted, ["Fs(./js/lib)"], root, programs, places, by), "Refused", /could change its own next run/);
  if (calls > 170) throw new Error(`the disk was asked ${calls} times`);
  // A run that writes nothing has nothing to be kept from.
  fs.writeFileSync(join(root, "js/host.mjs"), 'import "./lib/x1.js";');
  await ready(root, ["Fs.Read(./js/lib)"], { program: ["js/host.mjs"] });
});

test("what settles a run isn't made in the folder it starts in", async () => {
  const root = project();
  fs.rmSync(join(root, "cairn.toml"));
  const up = join(root, "data");
  const NO = /settle how a program started in this folder is run/;
  const f = await ready(up, ["Fs(.)"]);
  for (const p of ["package.json", "Package.JSON", "./package.json", "package-lock.json", "node_modules", "deep/../package.json"]) {
    for (const [what, more] of [["write", ["x"]], ["append", ["x"]], ["folder", []], ["remove", []]]) await fails(f[what](p, [], ...more), "Refused", NO, `${what} ${p}`);
  }
  await fails(f.folder("node_modules/a", []), "Refused", NO);
  await fails(f.write("package.json", ["."], "x"), "Refused", NO);
  same(fs.readdirSync(up).sort(), ["a.txt", "deep", "deep.home"]);
  // Further down it is a file like others, and so it is where nothing starts.
  await f.write("deep/package.json", [], "x");
  await (await ready(root, ["Fs(./data)"])).write("data/package.json", [], "x");
  same(await f.text("package.json", []), "x");
});

test("a pipe is no project's settings, nor is what others keep above a program's own folder", async () => {
  const root = project();
  const away = project();
  fs.rmSync(join(away, "cairn.toml"));
  fs.writeFileSync(join(root, "cairn.toml"), `[database]\nfile = "${join(away, "data/a.txt").replaceAll("\\", "/")}"\n`);
  const at = (name) => {
    fs.mkdirSync(join(root, name), { recursive: true });
    return pathToFileURL(join(root, name, "a.mjs")).href;
  };
  const text = async (mine) => makeFiles(system, (await filesReady(["Fs.Read(./data)"], { folder: away }, undefined, mine)).given).text("data/a.txt", []);
  same(await text(at(".cairn-run-x")), "inside");
  await fails(text(at("built")), "Refused", /only `Std\.Db` reaches/);
  if (!windows) {
    execFileSync("mkfifo", [join(away, "cairn.toml")]);
    same(await text(at(".cairn-run-x")), "inside");
  }
});

test("what a grant may not hold is named from where paths start, however that is written", async () => {
  const root = project();
  fs.mkdirSync(join(root, "built"));
  const other = `${root}-too`;
  roots.push(other);
  link(root, other);
  // As on Windows, where the folder a program is started in may have a short name.
  for (const from of [root, other]) await fails(ready(from, ["Fs(./src)"]), "Refused", /write where `src` is/, from);
});

test("no settings of a project are written, whatever the folder", async () => {
  const root = project();
  const f = await opened(root);
  fs.mkdirSync(join(root, "data/inner"));
  fs.writeFileSync(join(root, "data/inner/cairn.toml"), "[package]");
  const NO = /settle how a project is run/;
  for (const p of ["data/cairn.toml", "data/Cairn.TOML", "data/cairn.\u200ctoml", "data/deep/cairn.toml", "data/cairn.toml/x", "data/inner/cairn.toml"]) {
    for (const [what, more] of [["write", ["x"]], ["append", ["x"]], ["folder", []], ["remove", []]]) await fails(f[what](p, [], ...more), "Refused", NO, `${what} ${p}`);
  }
  await fails(f.write("cairn.toml", ["data"], "x"), "Refused", NO);
  same(await f.text("data/inner/cairn.toml", []), "[package]");
  await f.write("data/my-cairn.toml", [], "x");
});

test("what was given up on changes nothing afterwards", async () => {
  const root = project();
  const f = await opened(root);
  const gone = AbortSignal.abort();
  for (const p of [() => f.write("data/a.txt", [], "late", gone), () => f.write("data/new.txt", [], "late", gone), () => f.append("data/a.txt", [], "late", gone), () => f.append("data/new.txt", [], "late", gone), () => f.remove("data/a.txt", [], gone), () => f.folder("data/late", [], gone)]) await fails(p, "Failed", /given up on/, `${p}`);
  const names = fs.readdirSync(join(root, "data"));
  same([await f.text("data/a.txt", []), names.filter((n) => /new|late|partial/.test(n))], [fs.readFileSync(join(root, "data/a.txt"), "utf8"), []]);
  same((await f.text("data/a.txt", [])).includes("late"), false);
});

test("nor does what was given up on while it was being done", async () => {
  const root = project();
  const grants = await filesGrants(system, ["Fs(./data)"], root);
  // The one who asked leaves as soon as the disk has done this.
  const leaves = (after, count = 1) => {
    const c = new AbortController();
    let n = 0;
    const did = async (...given) => {
      const got = await system.fs[after](...given);
      if (++n === count) c.abort();
      return got;
    };
    return [makeFiles({ ...system, fs: { ...system.fs, [after]: did } }, { grants, base: root }), c.signal];
  };
  const names = () => fs.readdirSync(join(root, "data")).sort();
  const was = names();
  for (const count of [1, 2, 3]) {
    for (const [what, name, ...more] of [["append", "data/a.txt", "late"], ["append", "data/new.txt", "late"], ["write", "data/a.txt", "late"], ["folder", "data/x/y"], ["remove", "data/a.txt"]]) {
      const [f, signal] = leaves("open", count);
      const done = async () => {
        await f[what](name, [], ...more, signal);
        if (what !== "folder" && signal.aborted) throw new Error(`${what} ${name} was done, ${count}`);
      };
      await done().catch((e) => {
        if (!/given up on/.test(e.why ?? e.message ?? `${e}`)) throw e;
        // What was made before they left stays; nothing is made after.
        const made = what === "folder" && count > 1 ? ["x"] : [];
        same([names(), fs.readFileSync(join(root, "data/a.txt"), "utf8")], [[...was, ...made].sort(), "inside"], `${what} ${name}, ${count}`);
        if (made.length > 0) same(fs.readdirSync(join(root, "data/x")), []);
      });
      // One that was through before is done, and is put back for the next.
      fs.writeFileSync(join(root, "data/a.txt"), "inside");
      for (const n of ["new.txt", "x"]) fs.rmSync(join(root, "data", n), { recursive: true, force: true });
    }
  }
  // Between two folders, the second isn't made.
  const [f, signal] = leaves("mkdir");
  await fails(f.folder("data/x/y", [], signal), "Failed", /given up on/);
  same(fs.readdirSync(join(root, "data/x")), []);
});

test("a path has only so many folders in it", async () => {
  const f = await opened(project());
  await fails(f.folder(`data/${"a/".repeat(101)}`, []), "Refused", /at most 100 folders/);
});

test("the JavaScript a program is handed is the program's, with what that imports", async () => {
  const root = project();
  for (const d of ["js/lib/deep", "js/far", "js/old", "js/data"]) fs.mkdirSync(join(root, d), { recursive: true });
  const put = (name, text) => fs.writeFileSync(join(root, "js", name), text);
  put("host.mjs", 'import { a } from "./lib/a.mjs";\nconst later = () => import(/* a bundler\'s */ "./far/late.mjs");\nconst rows = "./data/rows.json";\n');
  put("lib/a.mjs", 'export * from\n  "./deep/b.mjs";\nrequire("../old/c");\n');
  for (const f of ["lib/deep/b.mjs", "far/late.mjs", "old/c.js", "data/rows.json"]) put(f, "");
  for (const handed of [join(root, "js/host.mjs"), "js/host.mjs", pathToFileURL(join(root, "js/host.mjs")).href]) {
    for (const g of ["js", "js/lib", "js/lib/deep", "js/far", "js/old"]) await fails(ready(root, [`Fs(./${g})`], { program: [handed] }), "Refused", /could change its own next run/, g);
    await ready(root, ["Fs(./js/data)"], { program: [handed] });
  }
});

test("a granted folder that is a link leads nowhere its grant doesn't say", async () => {
  const root = project();
  const away = project();
  fs.mkdirSync(join(away, ".ssh"));
  fs.mkdirSync(join(root, "data/.kept"));
  fs.mkdirSync(join(root, "tools"));
  link(join(away, "out"), join(root, "far"));
  link(join(away, ".ssh"), join(root, "keys"));
  link(join(root, "data/.kept"), join(root, "near"));
  link(join(away, ".ssh"), join(away, "shown"));
  const copiedFrom = project();
  for (const g of ["Fs.Read(./far)", "Fs(./far)", "Fs.Read(./keys)"]) await fails(opened(root, [g]), "Refused", /leads out of the folder it is in/, g);
  // From another folder of the same project, whose links came with it.
  await fails(opened(join(root, "tools"), ["Fs.Read(../far)"]), "Refused", /leads out of the folder it is in/);
  // Written whole, as a script writes it.
  for (const from of [root, copiedFrom]) await fails(opened(from, [`Fs.Read(${join(root, "far")})`]), "Refused", /leads out of the folder it is in/);
  // From a project in a folder that was copied whole, whose link is beside the project.
  const copied = project();
  fs.rmSync(join(copied, "cairn.toml"));
  fs.mkdirSync(join(copied, "app"));
  fs.writeFileSync(join(copied, "app/cairn.toml"), "");
  link(join(away, "out"), join(copied, "shared"));
  link(join(copied, "data"), join(copied, "same"));
  for (const g of ["../shared", ".././shared", "../data/../shared"]) await fails(opened(join(copied, "app"), [`Fs.Read(${g})`]), "Refused", /leads out of the folder it is in/, g);
  await opened(join(copied, "app"), ["Fs.Read(../same)"]);
  // Up past what was copied, and down again by another way to write its name.
  const again = `${copied}-again`;
  roots.push(again);
  link(copied, again);
  const capital = join(copied, "..", basename(copied).toUpperCase());
  for (const way of [again, ...(fs.existsSync(capital) ? [capital] : [])]) {
    await fails(opened(join(copied, "app"), [`Fs.Read(../../${basename(way)}/shared)`]), "Refused", /leads out of the folder it is in/, way);
    await opened(join(copied, "app"), [`Fs.Read(../../${basename(way)}/data)`]);
    await fails(opened(join(copied, "app"), [`Fs.Read(../../${basename(way)}/same/../shared)`]), "Refused", /leads out of the folder it is in/, way);
  }
  // By way of a link of its own that leads up.
  link(join(copied, ".."), join(copied, "all"));
  for (const g of ["../all", `../all/${basename(away)}`, `../../${basename(again)}/all/${basename(away)}`]) await fails(opened(join(copied, "app"), [`Fs.Read(${g})`]), "Refused", /leads out of the folder it is in/, g);
  await fails(opened(root, ["Fs.Read(./near)"]), "Refused", /starts with a dot is reached only where the grant itself has it/);
  // Outside, a link is whoever grants it's own; what hides itself is said even so.
  fs.rmSync(join(away, "cairn.toml"));
  link(join(away, "out"), join(away, "seen"));
  same(await (await opened(root, [`Fs.Read(${join(away, "seen")})`])).text(join(away, "seen/s.txt"), []), "SECRET");
  await fails(opened(root, [`Fs.Read(${join(away, "shown")})`]), "Refused", /starts with a dot/);
  await opened(root, [`Fs.Read(${join(away, ".ssh")})`]);
});

test("a folder above the granted one, swapped for a link, isn't followed", async () => {
  const root = project();
  const away = project();
  for (const [r, text] of [[root, "inside"], [away, "SECRET"]]) {
    fs.mkdirSync(join(r, "app/data"), { recursive: true });
    fs.writeFileSync(join(r, "app/data/s.txt"), text);
  }
  const f = await opened(root, ["Fs(./app/data)"]);
  same(await f.text("app/data/s.txt", []), "inside");
  fs.renameSync(join(root, "app"), join(root, "app.away"));
  link(join(away, "app"), join(root, "app"));
  for (const p of [() => f.text("app/data/s.txt", []), () => f.list("app/data", []), () => f.info("app/data", []), () => f.write("app/data/new.txt", [], "x"), () => f.append("app/data/s.txt", [], "x"), () => f.remove("app/data/s.txt", []), () => f.folder("app/data/n", [])]) await fails(p, "Refused", undefined, `${p}`);
  same([fs.readdirSync(join(away, "app/data")), fs.readFileSync(join(away, "app/data/s.txt"), "utf8")], [["s.txt"], "SECRET"]);
  // The granted folder itself, too.
  const g = await opened(away, ["Fs(./app/data)"]);
  fs.renameSync(join(away, "app/data"), join(away, "app/was"));
  link(join(away, "out"), join(away, "app/data"));
  await fails(g.info("app/data", []), "Refused");
  await fails(g.text("app/data/s.txt", []), "Refused");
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
  // Capitals and marks a disk passes over, which spell the same name to it.
  for (const p of ["data/app.\u200cdb-wal", "data/app.db\ufeff-journal"]) await fails(f.write(p, [], "x"), "Refused", /only `Std\.Db` reaches/, p);
  const s = await opened(root, undefined, { kept: [join(root, "data/shop")] });
  await fails(s.write("data/\u017fhop-wal", [], "x"), "Refused", /only `Std\.Db` reaches/);
  // One capital that two small letters have, and one that isn't there to be asked about.
  const d = await opened(root, undefined, { kept: [join(root, "data/stra\u00dfe.db")] });
  await fails(d.write("data/STRA\u1e9eE.DB-wal", [], "x"), "Refused", /only `Std\.Db` reaches/);
  // In a folder that has another name as well.
  if (process.platform === "darwin") {
    const twin = `/System/Volumes/Data${root}/data`;
    const t = await opened(root, [`Fs(${twin})`], { kept: [db] });
    for (const p of ["app.db", "app.db-wal", "app.db-shm"]) await fails(t.write(`${twin}/${p}`, [], "x"), "Refused", /only `Std\.Db` reaches/, p);
    // How a Mac writes a dot, on a disk that can't have one there.
    await fails(f.info("data/\uf029env", []), "Refused", /some disks take for another/);
  }
  // As Georgian's old capitals, which one kind of disk takes for the usual letters.
  const g = await opened(root, undefined, { kept: [join(root, "data/\u10d0.db")] });
  await fails(g.write("data/\u10a0.db-wal", [], "x"), "Refused", /only `Std\.Db` reaches/);
  // Under a name that no table has: by which file it is.
  fs.writeFileSync(join(root, "data/kept.db-wal"), "log");
  fs.linkSync(join(root, "data/kept.db-wal"), join(root, "data/log.txt"));
  const o = await opened(root, undefined, { kept: [join(root, "data/kept.db")] });
  await fails(o.text("data/log.txt", []), "Refused", /only `Std\.Db` reaches/);
  // One whose name only begins the same way is another file.
  await s.write("data/shopping.txt", [], "milk");
});

test("a copy of the database beside it isn't reached either", async () => {
  const root = project();
  const db = join(root, "data/app.db");
  const stamp = "backup-20261229T163942-731Z";
  const part = "0b8f7a52-5a0e-4c0e-9d5e-0d7a3f1f2b11.partial";
  const copies = [`app.db.${stamp}`, `app.db.${stamp}.partial`, `app.db.${stamp}-wal`, "app.db.backup-monday", `app.db.${part}`, `app.db.${part}-journal`];
  for (const p of ["app.db", ...copies]) fs.writeFileSync(join(root, "data", p), "rows");
  fs.linkSync(join(root, "data", copies[0]), join(root, "data/other.txt"));
  const f = await opened(root, undefined, { kept: [db] });
  const held = /a copy of the project's database/;
  for (const p of [...copies, "other.txt", "APP.DB.BACKUP-MONDAY"].map((p) => `data/${p}`)) {
    await fails(f.text(p, []), "Refused", held, p);
    await fails(f.open(p, [], 1), "Refused", held, p);
    await fails(f.info(p, []), "Refused", held, p);
    await fails(f.write(p, [], "x"), "Refused", held, p);
    await fails(f.append(p, [], "x"), "Refused", held, p);
    await fails(f.remove(p, []), "Refused", held, p);
  }
  // Nor is one made that the next person would take for a copy.
  for (const p of ["data/app.db.backup-20270101T000000-000Z", `data/app.db.${part.replace("0", "1")}`]) await fails(f.write(p, [], "x"), "Refused", held, p);
  for (const p of copies) same(fs.readFileSync(join(root, "data", p), "utf8"), "rows");
  if (process.platform === "darwin") {
    const twin = `/System/Volumes/Data${root}/data`;
    const t = await opened(root, [`Fs(${twin})`], { kept: [db] });
    await fails(t.text(`${twin}/${copies[0]}`, []), "Refused", held);
  }
  // One that a person put in a folder of its own is a file like any other there, and so is one
  // that only sounds like it.
  fs.mkdirSync(join(root, "data/kept"));
  fs.copyFileSync(join(root, "data", copies[0]), join(root, "data/kept", copies[0]));
  same(await f.text(`data/kept/${copies[0]}`, []), "rows");
  for (const p of ["data/app.db.txt", "data/app.db.partial", "data/app.backup-1", "data/my-app.db.backup-1", "data/own.db.backup-1"]) await f.write(p, [], "mine");
});

test("the database is found by the program's host, or in the project's own settings", async () => {
  const root = project();
  fs.writeFileSync(join(root, "data/real.db"), "rows");
  const DB = /only `Std\.Db` reaches/;
  const held = async (f, name) => {
    for (const p of [name, `${name}-wal`, `${name}-journal`]) await fails(f.write(p, [], "x"), "Refused", DB, p);
    await fails(f.text(name, []), "Refused", DB);
  };
  await held(await ready(root, ["Fs(./data)"], {}, { __proto__: null, file: "data/real.db", root }), "data/real.db");
  // A program that doesn't use it, whose host says nothing of it.
  fs.writeFileSync(join(root, "cairn.toml"), '[package]\nname = "a"\nfile = "no"\n\n [ database ]\ndialect = "sqlite"\nfile = "data/real.db" # here\n[run]\n');
  await held(await ready(root, ["Fs(./data)"]), "data/real.db");
  fs.mkdirSync(join(root, "tools"));
  await held(await ready(join(root, "tools"), ["Fs(../data)"]), "../data/real.db");
  // With a space in it that JavaScript doesn't take for one, and the compiler does.
  fs.writeFileSync(join(root, "cairn.toml"), '\u0085[database]\u0085\nfile =\u0085"data/real.db"\n');
  await held(await ready(root, ["Fs(./data)"]), "data/real.db");
  // Its file is a link to one in a granted folder.
  if (!windows) {
    fs.writeFileSync(join(root, "cairn.toml"), "");
    link("data/real.db", join(root, "app.db"));
    await held(await ready(root, ["Fs(./data)"], {}, { __proto__: null, file: "app.db", root }), "data/real.db");
  }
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
  // What is named in it is in it, and never it: a visitor's name for a file may be `.`.
  await f.folder("empty", deep);
  for (const p of [".", "x/.."]) await fails(f.remove(p, [...deep, "empty"]), "Refused", /which nothing in it takes away/, p);
  yes(fs.existsSync(join(root, "data/deep/empty")), "it was taken away");
  await f.remove("empty", deep);
  // Nor is it saved as a file while it isn't there.
  for (const p of [".", "./", "x/.."]) for (const how of ["write", "append"]) await fails(f[how](p, [...deep, "empty"], "x"), "Refused", /is a folder/, `${how} ${p}`);
  yes(!fs.existsSync(join(root, "data/deep/empty")), "a file is in the folder's place");
});

test("nobody is told to grant the lot", async () => {
  const f = await opened(project());
  for (const p of ["/x.txt", "../x.txt", "../../x.txt", "x.txt"]) await fails(f.text(p, []), "Refused", /as in `Fs\.Read\(\.\/data\)`$/, p);
});

test("a path of many dots is answered at once", async () => {
  const f = await opened(project());
  // What said whether a folder is one to name took 1.6 times as long for each dot more.
  const from = performance.now();
  await fails(f.text(`../${".".repeat(42)}x/y`, []), "Refused", /its host would grant/);
  yes(performance.now() - from < 2000, `${Math.round(performance.now() - from)} ms`);
});

test("a file that is only for reading isn't saved over", async () => {
  // Whoever runs the machine may write to anything.
  if (process.getuid?.() === 0) return;
  const root = project();
  const f = await opened(root);
  const at = join(root, "data/a.txt");
  fs.chmodSync(at, 0o444);
  await fails(f.write("data/a.txt", [], "x"), "Failed", /doesn't let this program/);
  await fails(f.append("data/a.txt", [], "x"), "Failed", /doesn't let this program/);
  same([fs.readFileSync(at, "utf8"), fs.readdirSync(join(root, "data")).sort()], ["inside", ["a.txt", "deep", "deep.home"]]);
  fs.chmodSync(at, 0o644);
});

test("a test has its own files, and only so much room", async () => {
  const root = project();
  fs.mkdirSync(join(root, "tests/files/deep"), { recursive: true });
  fs.writeFileSync(join(root, "tests/files/deep/a.txt"), "mine");
  if (!windows) {
    execFileSync("mkfifo", [join(root, "tests/files/pipe")]);
    link(join(root, "out/s.txt"), join(root, "tests/files/l.txt"));
  }
  fs.mkdirSync(join(root, "run"));
  const under = pathToFileURL(`${join(root, "run")}/`);
  const one = async () => (await filesReady([], { test: root, under }, undefined, "")).later();
  const f = await one();
  same([await f.list(".", []), await f.text("deep/a.txt", [])], [["deep/"], "mine"]);
  await f.write("b.txt", [], "x");
  same(await (await one()).list(".", []), ["deep/"]);
  const big = new Uint8Array(64 * 1024 * 1024);
  for (let i = 0; i < 3; i++) await f.write("big.txt", [], big);
  await fails(async () => {
    for (let i = 0; i < 3; i++) await f.write("big.txt", [], big);
  }, "Failed", /as much as it may/);
  // A link there is a stranger's way to a folder that isn't the project's.
  fs.rmSync(join(root, "tests/files"), { recursive: true });
  link(join(root, "out"), join(root, "tests/files"));
  await fails(one(), "Refused", /`tests\/files` is a link/);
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
    cut("such a name is seen", "if (parts.some(filesHidden))", "if (false)"),
    cut("whatever comes before it unseen", "/^[\\p{Default_Ignorable_Code_Point}\\p{Cc}]*\\./u", "/^\\./u"),
    cut("and isn't listed", "filesHidden(e.name) || ", ""),
  ],
  "a run can't be let write to what decides its next run": [
    cut("a folder that holds the program", "holds.get(await number(found)) ?? ", ""),
    cut("a folder in the program's", "?? held.get((await above(found, false)).find((n) => held.has(n)))", ""),
    cut("by its real place", "found = await fs.realpath(asked);", "found = asked;"),
    cut("by a Mac's other place for it", "if (mac && (await number(twin)", "if (false && (await number(twin)"),
  ],
  "a project's own parts are found, whoever starts the program and from where": [
    cut("by the settings above them", "programs.push(...[...FILES_PROJECT, ...modules].map((p) => path.join(at, p)));", ""),
    cut("above what is granted, too", "...wanted.map((g) => path.resolve(base, g.slice(", "...[].map((g) => path.resolve(base, g.slice("),
    cut("the migrations", '"tests", "db"', '"tests"'),
  ],
  "the JavaScript a program is handed is the program's, with what that imports": [
    cut("what it imports", "all.add(p);", ""),
    cut("as an `import` has it", '(`${p}`.startsWith("file:") ? fileURLToPath(p) : path.resolve(from, `${p}`))', "path.resolve(from, `${p}`)"),
  ],
  "the JavaScript a program is handed is held where an import would find it": [
    cut("the folder it would be in", "places.add(dir);", ""),
    cut("the nearest one that is there", "else at = up;", "else break;"),
    cut("read as the address it is", "ways.add(fileURLToPath(new URL(said, pathToFileURL(real))));", ""),
    cut("with a comment on the way", "(?:(?:\\/\\*(?:[^*]|\\*(?!\\/)){0,999}\\*\\/|\\/\\/[^\\n]{0,999}\\n)\\s{0,99}){0,9}", ""),
    cut("where `require` has another name", "const loose = FILES_LOOSE.test(text);", "const loose = false;"),
    cut("as it is read, not as it is written", "(_, a, b, c, d) => d ??", "(_, a, b, c, d) => _ ??"),
    cut("from where the process was started", "if (bare) ways.add(path.resolve(said));", ""),
    cut("what a package starts with", 'for (const n of ["index.js", "package.json"])', 'for (const n of ["index.js"])'),
    cut("a link to a file that isn't there", "else if (await fs.readlink(path.resolve(base, p)).catch(() => null)) places = [...places, path.resolve(base, p)];", ""),
    cut("a link to a folder that isn't there", "if (to !== undefined) at = path.resolve(await fs.realpath(up).catch(() => up), to);", "if (false);"),
    cut("which JavaScript it was is said", "const js = by.get(own);", "const js = undefined;"),
    cut("only what could be made there", "else if (filesHidden(path.basename(at))) break;", ""),
  ],
  "the JavaScript a project's settings name is the project's": [cut("they are read", "said.modules.push(value);", "")],
  "the project a loader is in is found by the loader": [cut("from its own folder up", "starts.push(path.dirname(at));", "")],
  "what a grant may not hold is named from where paths start, however that is written": [cut("as it really is", "[base, home].map(", "[base].map(")],
  "thousands of files may be named, and each folder is read once": [
    cut("it is read once", "if (!read.has(dir)) {", "{"),
    cut("a plain file isn't asked about", "if (!entry.isFile()) out.push(p);", "out.push(p);"),
  ],
  "what settles a run isn't made in the folder it starts in": [
    cut("in a file's place", "await ours(folder, last(p), p);", ""),
    cut("nor a folder's", "await ours(folder, p.parts[i], p);", ""),
    cut("only there", "if (start !== null && same(start, await fs.stat(folder.of(), { bigint: true }))) throw", "if (true) throw"),
  ],
  "a pipe is no project's settings, nor is what others keep above a program's own folder": [
    cut("what the command made isn't looked above", 'if (!path.basename(path.dirname(at)).startsWith(".cairn-run")) starts', "starts"),
    cut("the settings are a file", "(await fs.stat(file).catch(() => null))?.isFile()", "true"),
  ],
  "nor does what was given up on while it was being done": [
    cut("before a line is added", "          wanted(signal);\n          await put(h, bytes);", "          await put(h, bytes);"),
    cut("before a folder is made", "          wanted(signal);\n          await fs.mkdir(", "          await fs.mkdir("),
    cut("an empty file isn't left", "if (same(now, s) && now.size === 0n) await fs.unlink(folder.of(last(p)));", ""),
  ],
  "no settings of a project are written, whatever the folder": [cut("the name is looked for", 'if (writes && parts.some((p) => filesFold(p) === "cairn.toml")) throw', "if (false) throw")],
  "what was given up on changes nothing afterwards": [
    cut("it is asked before the change", "if (signal?.aborted) throw", "if (false) throw"),
  ],
  "a path has only so many folders in it": [cut("they are counted", "if (parts.length > FILES_DEEP) throw", "if (false) throw")],
  "a granted folder that is a link leads nowhere its grant doesn't say": [
    cut("it doesn't lead out", "if (out) throw", "if (false) throw"),
    cut("of the project it is in", '(await number(path.join(at, "cairn.toml")).catch(() => null)) !== null', "false"),
    cut("nor out of what is beside the project", "out = !(await above(found, false)).includes(await number(top));", ""),
    cut("nor by another way to write its name", "top = path.join(top, part);", ""),
    cut("nor up again by a link", "(is >= 0 && next >= is)", "false"),
    cut("nor to what is hidden", "if (found.split(path.sep).some((p) => filesHidden(p) && !said.has(p))) throw", "if (false) throw"),
  ],
  "a folder above the granted one, swapped for a link, isn't followed": [
    cut("the open folder says where it is", "if ((await fs.readlink(`/proc/self/fd/${at.fd}`)) !== real) throw linked(name);", ""),
    cut("nothing is asked by its path alone", "await within(p, [], async (folder) => about(await fs.stat(folder.of(), { bigint: true })))", "about(await fs.stat(p.real, { bigint: true }))"),
  ],
  "the database is found by the program's host, or in the project's own settings": [
    cut("in the settings", "if (named !== undefined) await keep(at, named);", ""),
    cut("with the compiler's spaces", 'manifest.replaceAll("\\u0085", " ")', "manifest"),
    cut("by its host", 'if (typeof file === "string") await keep(own(database, "root") ?? base, file);', ""),
    cut("where it really is", "await fs.realpath(at).catch(() => at));", "at);"),
  ],
  "a run's trace is no file in a folder the program was granted": [
    cut("it is looked for in each", "throw filesFail(\"Refused\", `the trace \\`${trace}\\` would", "if (false) throw filesFail(\"Refused\", `the trace \\`${trace}\\` would"),
    cut("where a link leads", "if (to === null) break;\n    at = path.isAbsolute(to)", "break;\n    at = path.isAbsolute(to)"),
    cut("up from where it led", "    at = folder + path.sep + path.basename(at);", "    at = path.resolve(at);"),
    cut("by the folder's number", "!above.includes(await filesNumber(fs, g.real))", "true"),
    cut("and those above it", "above.push(n);\n  return", "{\n    above.push(n);\n    break;\n  }\n  return"),
    cut("one file with two names", "there.nlink > 1", "there.nlink > 9"),
    cut("but one no program sees", "path.relative(g.real, at).split(path.sep).some(filesHidden) :", "false :"),
  ],
  "nobody is told to grant the lot": [cut("the folder is one to name", "/^(?:(?:\\.\\.?\\/)*(?:\\.\\.?)?|(?:[a-z]:)?\\/?)$/i.test(folder)", 'folder === "."')],
  "a path of many dots is answered at once": [cut("each part ends where the next begins", "/^(?:(?:\\.\\.?\\/)*(?:\\.\\.?)?|(?:[a-z]:)?\\/?)$/i.test(folder)", "/^((\\.\\.?\\/?)+|([a-z]:)?\\/?)$/i.test(folder)")],
  "a file that is only for reading isn't saved over": [cut("the file is asked", "await fs.access(folder.of(last(p)), 2);", "")],
  "a test has its own files, and only so much room": [
    cut("there is an end to it", "if ((room -= bytes.length) < 0) throw", "if (false) throw"),
    cut("the folder is the project's", 'if (path.relative(real, from) !== "") throw filesFail("Refused", "`tests', 'if (false) throw filesFail("Refused", "`tests'),
    cut("only files are copied", "return s.isFile() || s.isDirectory();", "return true;"),
  ],
  "the project's database isn't reached, by its name or by another": [
    cut("its name, and what SQLite keeps beside it", '["", "-wal", "-shm", "-journal"]', '[""]'),
    cut("no more than those", "filesFold(k + end) === filesFold(at)", "filesFold(at).startsWith(filesFold(k + end))"),
    cut("another name of the same file", "if (other !== null && same(other, s))", "if (false)"),
    cut("in small letters or capitals", ".toLowerCase().toUpperCase().toLowerCase()", ""),
    cut("in letters that have two capitals", ".toLowerCase().toUpperCase().toLowerCase()", ".toLowerCase()"),
    cut("in a capital that has two letters", ".toLowerCase().toUpperCase().toLowerCase()", ".toUpperCase().toLowerCase()"),
    cut("in Georgian's old capitals", ".replace(/[\\u2d00-\\u2d25]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0x1c30))", ""),
    cut("the log is known by its number", "for (const end of FILES_BESIDE) {", 'for (const end of [""]) {'),
    cut("in a folder with two names", "if (beside && same(beside,", "if (false && same(beside,"),
    cut("nor in what a Mac writes for a dot", "if (mac && /[\\uf000-\\uf0ff]/.test(parts.join(\"\"))) throw", "if (false) throw"),
    cut("with nothing unseen in it", 'p.replace(/\\p{Default_Ignorable_Code_Point}/gu, "")', "p"),
  ],
  "a copy of the database beside it isn't reached either": [
    cut("a finished one", "(backup-|[0-9a-f-]{36}", "([0-9a-f-]{36}"),
    cut("and one being made", "(backup-|[0-9a-f-]{36}\\.partial)", "(backup-)"),
    cut("only beside the database", "if (beside && same(beside,", "if (beside || same(beside,"),
    cut("under another name", "if (s.nlink < 2n) continue;", "continue;"),
    cut("the database's own copies only", "filesFold(at).startsWith(filesFold(k)) && ", ""),
    cut("in small letters or capitals", ".toLowerCase().toUpperCase().toLowerCase()", ""),
  ],
  "a program's own folder holds what is asked for in it": [
    cut("a path stays in it", "if (i > 0 && !filesUnder(path, from, full)) throw", "if (false) throw"),
    cut("it isn't in itself", "if (p.itself) throw refused(`\\`${name}\\` is \\`${inside", "if (false) throw refused(`\\`${name}\\` is \\`${inside"),
    cut("nor saved in its own place", "p.parts.length === 0 || p.itself", "p.parts.length === 0"),
    cut("nor added to", "if (p.itself) throw refused(`\\`${name}\\` is a folder`);", ""),
    cut("no name is empty", 'if (part === "") throw refused("an empty path names no file or folder");', ""),
  ],
  "what is too large isn't read, and what grows is stopped": [
    cut("while it is read, whatever it says it holds", "if (n > most) throw", "if (false) throw"),
    cut("before it is written", "if (bytes.length > most) throw", "if (false) throw"),
  ],
  "Windows's other ways to spell a file are refused": [cut("they are looked for", "if (windows && parts.some(filesOdd))", "if (false)")],
  "a save takes the old one's place whole, and keeps who may read it": [
    cut("it is written beside its place", "const h = await open(folder, made, p, MAKE, mode);", "const h = await fs.open(folder.of(last(p)), \"w\"); await fs.writeFile(folder.of(made), bytes);"),
    cut("who may read it is kept", "const mode = was === null ? 0o666 : Number(was.mode & 0o777n);", "const mode = 0o666;"),
  ],
  "a file that is saved again while it is looked at is looked at again": [cut("one that has gone is opened once more", 'if (e?.code === "ENOENT") return false;', "")],
  "a folder swapped between two looks at what was opened gives nothing from outside": [cut("it is looked at more than once", "const FILES_LOOKS = 5;", "const FILES_LOOKS = 1;")],
  "a folder swapped between the two names a save is given has nothing put outside": [
    cut("its name is said from the folder it was made in", "folder.of(apart ? `${part}/../${last(p)}` : last(p))", "folder.of(last(p))"),
  ],
  "a file is read a line at a time, whatever its size, and closed": [
    cut("a line has an end", "if (r.rest.length > FILES_LINE || got.some((l) => l.length > FILES_LINE)) throw", "if (false) throw"),
    cut("half a letter is no text", "{ stream: !r.done }", "{ stream: true }"),
    cut("the run's end closes it", "for (const id of [...readers.keys()]) await does.close(id);", ""),
  ],
};
// Which can only be seen to be missing on some systems.
const ONLY = { "the open folder says where it is": process.platform === "linux", "by a Mac's other place for it": process.platform === "darwin", "in a folder with two names": process.platform === "darwin", "by the folder's number": process.platform === "darwin", "and those above it": process.platform === "darwin", "nor in what a Mac writes for a dot": process.platform === "darwin", "while it is read, whatever it says it holds": process.platform === "linux", "the whole way is held, not its end": process.platform === "darwin" };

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
  // A test that always fails would seem to need every defence: with nothing taken out, all pass.
  const whole = () => new Promise((r) => spawn(process.execPath, [self], { stdio: ["ignore", "inherit", "inherit"] }).on("exit", r));
  const [plain] = await Promise.all([whole(), some(), some(), some()]);
  if (plain !== 0) {
    console.log("\nThe tests fail with nothing taken out.");
    return 1;
  }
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
