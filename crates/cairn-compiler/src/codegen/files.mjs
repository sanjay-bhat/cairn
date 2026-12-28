// `Std.Fs`'s host half (decision 0132): files in the folders a run was granted, and nowhere
// else. The loader joins this file to itself, and loses its `export` line and the
// `files-alone` region, whose names it has.
//
// Between a look at where a path leads and the opening of it, another program can put a link
// in its place. So no link in a granted folder is followed, not one that stays inside either.
// The folder a file is in is opened, and then named by what is open and not by its path, which
// is what the systems' `openat` family is for and Node has no way to call:
//   Linux     each folder on the way in turn, through `/proc/self/fd/<the last>`, which says
//             too that the granted one is still where it was.
//   macOS     at once, since `O_NOFOLLOW_ANY` refuses a link anywhere in a path. Then it is
//             `/.vol/<disk>/<number>`, which stays that folder whatever is put in its place.
//   Others    by its path, after all, and what was opened is compared with what the path names
//             before a byte is read or written. Another program, at the right moment, could have
//             an empty file or folder made elsewhere, or a file taken away. Windows is one, and
//             so is a disk on macOS whose files have no such numbers (exFAT, FAT).
//
// Every failure is an `Error` whose `name` is the case of `FsError` and whose `message` is what
// the case carries. No message says where the project is.

// @region files-alone: what the loader has already, under the same name.
const CorePromise = Promise;
// @end files-alone

// @region files: left out of a module that binds none of `cairn:files`.
// The most a file read or written whole may hold, a line, and the names of one folder.
const FILES_MOST = 64 * 1024 * 1024;
const FILES_LINE = 1024 * 1024;
// The most folders a path may have in it: on Linux each is opened from the last.
const FILES_DEEP = 100;
const FILES_NAMES = 100_000;

const filesOurs = new WeakSet();
const filesFail = (name, message = "") => {
  const e = new Error(message);
  e.name = name;
  filesOurs.add(e);
  return e;
};

// How this system is asked: `way` is one of the three above.
const filesSystem = async (way) => {
  const fs = await import("node:fs");
  const path = await import("node:path");
  const c = fs.constants;
  const there = (p) => {
    try {
      return fs.statSync(p).isDirectory();
    } catch {
      return false;
    }
  };
  way ??= process.platform === "darwin" ? "number" : process.platform === "linux" && there("/proc/self/fd") ? "walk" : "after";
  return {
    fs: fs.promises,
    path,
    way,
    windows: process.platform === "win32",
    mac: process.platform === "darwin",
    // Not waited for: opening a pipe nobody writes to would never end.
    never: (way === "number" ? 0x20000000 : (c.O_NOFOLLOW ?? 0)) | (c.O_NONBLOCK ?? 0) | (c.O_NOCTTY ?? 0),
    READ: c.O_RDONLY,
    FOLDER: c.O_RDONLY | (c.O_DIRECTORY ?? 0),
    MAKE: c.O_WRONLY | c.O_CREAT | c.O_EXCL,
    ADD: c.O_WRONLY | c.O_APPEND,
  };
};

// What the system said, as a case of `FsError`. `name` is the path as the program wrote it.
const filesFailure = (e, name) => {
  if (filesOurs.has(e)) return e;
  const at = `\`${name}\``;
  switch (e?.code) {
    case "ENOENT":
      return filesFail("NotFound", name);
    case "ELOOP":
    case "EMLINK":
      return filesFail("Refused", `${at} is a link, or is reached through one, and no link in a granted folder is followed`);
    case "ENOTDIR":
      return filesFail("Refused", `a part of ${at} isn't a folder, or is a link, and no link in a granted folder is followed`);
    case "EISDIR":
      return filesFail("Refused", `${at} is a folder`);
    case "ENXIO":
      return filesFail("Refused", `${at} isn't a file`);
    case "ENOTEMPTY":
      return filesFail("Refused", `${at} is a folder with something in it, which may be a name that starts with a dot and isn't listed`);
    case "EACCES":
    case "EPERM":
      return filesFail("Failed", `the system doesn't let this program at ${at}`);
    case "ENOSPC":
    case "EDQUOT":
      return filesFail("Failed", "the disk is full");
    case "EROFS":
      return filesFail("Failed", `${at} is on a disk that can't be written to`);
    case "EMFILE":
    case "ENFILE":
      return filesFail("Failed", "too many files are open");
    case "ENAMETOOLONG":
      return filesFail("Refused", "the path is too long for this system");
    default:
      return filesFail("Failed", `the system couldn't do that with ${at}${typeof e?.code === "string" ? ` (${e.code})` : ""}`);
  }
};

// Names Windows keeps for devices, and ways to spell a file so that it isn't seen to be one:
// a stream beside it (`a.txt:b`), a dot or a space it drops, the short name it made up.
const FILES_DEVICE = /^(con|prn|aux|nul|conin\$|conout\$|com[0-9\u00b9\u00b2\u00b3]|lpt[0-9\u00b9\u00b2\u00b3])\s*(\..*)?$/i;
const filesOdd = (part) => /[<>:"|?*\u0000-\u001f]|[. ]$|~[0-9]/.test(part) || FILES_DEVICE.test(part);

// Whether `at` is `folder` or in it, on paper: both are whole paths with no `..`.
const filesUnder = (path, folder, at) => {
  const from = path.relative(folder, at);
  return from !== ".." && !from.startsWith(`..${path.sep}`) && !path.isAbsolute(from);
};
// One spelling for all that a disk may take for the same name: capitals (`\u017f` is an `s` to
// Apple's, and `\u1e9e` a small `\u00df`), letters in one piece or two, and characters that show
// nothing, which HFS+ and exFAT pass over.
const filesFold = (p) => p.replace(/\p{Default_Ignorable_Code_Point}/gu, "").toLowerCase().toUpperCase().toLowerCase().normalize("NFC");
// Whether `at` is the database `k`, or one of the files SQLite keeps beside it.
const filesDatabaseIs = (k, at) => ["", "-wal", "-shm", "-journal"].some((end) => filesFold(k + end) === filesFold(at));
const filesHidden = (name) => /^[\p{Default_Ignorable_Code_Point}\p{Cc}]*\./u.test(name);

// What a piece of JavaScript asks for by a path, `from "./lib/a.mjs"`, `require("./conf")`, or
// that has the name of code, as a worker's does.
const FILES_IMPORT = /\b(?:from|import|require)\s{0,99}\(?\s{0,99}(?:\/\*[^]{0,999}?\*\/\s{0,99})?(["'\x60])((?:\.{0,2}\/|file:)(?:(?!\1)[^\n]){1,999})\1|(["'\x60])((?:\.{0,2}\/|file:)(?:(?!\3)[^\n]){1,999}\.(?:[cm]?[jt]s|wasm|node)(?:[?#](?:(?!\3)[^\n]){0,99})?)\3/g;
// `programs`, and what the JavaScript among them imports by a path: a run's code as well. `places`
// are the folders those are in, there or not: `require` takes a `conf.js` before a `conf.json`,
// and an import may put up with a file that isn't there, until it is.
const filesImported = async ({ fs, path }, programs) => {
  const { fileURLToPath, pathToFileURL } = await import("node:url");
  const all = new Set(programs);
  const places = new Set();
  // One added on the way is looked at too.
  for (const at of all) {
    if (!/\.[cm]?[jt]s$/i.test(at)) continue;
    const real = await fs.realpath(at).catch(() => at);
    const text = await fs.readFile(real, "utf8").catch(() => "");
    for (const [, , by, , code] of text.matchAll(FILES_IMPORT)) {
      // An `import` reads an address, where `%20` is a space, and `require` a path.
      const named = [path.resolve(path.dirname(real), by ?? code)];
      try {
        named.push(fileURLToPath(new URL(by ?? code, pathToFileURL(real))));
      } catch {}
      for (const one of named) {
        places.add(path.dirname(one));
        for (const end of ["", ".js", ".json", ".node", "/index.js"]) all.add(one + end);
      }
    }
  }
  return { programs: [...all], places: [...places] };
};

// The folders of `grants`, each `Fs.Read(./data)`, `Fs.Write(./out)` or `Fs(./both)`, found
// from `base`. One that a program could write to may hold none of `programs`, which decide
// what the next run does: the manifest, the sources, the migrations. Nor any of `places`, where
// one would be found if it were made.
const filesGrants = async (system, grants, base, programs = [], places = []) => {
  const { fs, path, mac } = system;
  const all = [];
  const home = await fs.realpath(base).catch(() => base);
  // Which folder is which is asked of the disk: one may be written in more ways than one. A
  // folder with a dot before its name, on the way from the granted one, is never reached.
  const number = async (p) => {
    const s = await fs.stat(p, { bigint: true });
    return `${s.dev}:${s.ino}`;
  };
  const above = async (p, hidden) => {
    const numbers = [];
    for (let at = p, up; ; at = up) {
      numbers.push(await number(at));
      up = path.dirname(at);
      if (up === at || (hidden && path.basename(at).startsWith("."))) return numbers;
    }
  };
  // Each folder that has one of them somewhere in it, and each of them, with its name.
  const holds = new Map();
  const held = new Map();
  const hold = async (real, p) => {
    const is = await number(real);
    for (const n of await above(real, true)) holds.set(n, p);
    // macOS keeps what is a person's on a disk of its own, which is somewhere else as well.
    const twin = `/System/Volumes/Data${real}`;
    if (mac && (await number(twin).catch(() => null)) === is) for (const n of await above(twin, true)) holds.set(n, p);
    return is;
  };
  for (const p of programs) {
    const real = await fs.realpath(path.resolve(base, p)).catch(() => null);
    if (real !== null) held.set(await hold(real, p), p);
  }
  for (const p of places) {
    // One that isn't there would be made in the nearest folder that is.
    for (let at = p, real; real === undefined; at = path.dirname(at)) {
      real = await fs.realpath(at).catch(() => undefined);
      if (real !== undefined) await hold(real, p);
      // This program can't make a name that starts with a dot.
      else if (filesHidden(path.basename(at))) break;
    }
  }
  for (const text of grants) {
    const [, only, folder] = /^Fs(\.Read|\.Write)?\(([^]+)\)$/.exec(text) ?? [];
    if (folder === undefined) throw filesFail("Refused", `\`${text}\` names no folder: \`Fs.Read(./data)\` does`);
    const asked = path.resolve(base, folder);
    let found;
    try {
      found = await fs.realpath(asked);
      if (!(await fs.stat(found)).isDirectory()) throw filesFail("Refused", `\`${text}\` names a file: grant the folder it is in`);
    } catch (e) {
      throw filesOurs.has(e) ? e : filesFail("Refused", `there is no folder for \`${text}\` to grant`);
    }
    // A project that was copied brings its links and its grants with it, and whoever runs it
    // reads only the grant: so a folder in it, or in the one a path starts from, really is.
    // What is beside a project came with it too: a path that starts with `..` leads, by its
    // links, to nothing outside the folder those dots come to.
    const ups = path.isAbsolute(folder) ? "" : /^(\.\.([\\/]|$))*/.exec(path.relative(base, asked))[0];
    let out = !path.isAbsolute(folder) && !filesUnder(path, await fs.realpath(path.resolve(base, ups)), found);
    for (let at = asked, up; at !== up; up = at, at = path.dirname(at)) {
      if (at === base || (await number(path.join(at, "cairn.toml")).catch(() => null)) !== null) out ||= !filesUnder(path, await fs.realpath(at), found);
    }
    if (out) throw filesFail("Refused", `\`${text}\` is a link, or is reached through one, that leads out of the folder it is in, to \`${found}\`: grant that one by its own path`);
    const said = new Set([...asked.split(path.sep), ...home.split(path.sep)]);
    if (found.split(path.sep).some((p) => filesHidden(p) && !said.has(p))) throw filesFail("Refused", `\`${text}\` leads to \`${found}\`, and a name that starts with a dot is reached only where the grant itself has it`);
    const writes = only !== ".Read";
    const own = writes ? (holds.get(await number(found)) ?? held.get((await above(found, false)).find((n) => held.has(n)))) : undefined;
    if (own !== undefined) {
      // By its path from where paths start, which may be written in more ways than one.
      const at = path.resolve(base, own);
      const it = [base, home].map((b) => path.relative(b, at)).find((p) => !/^\.\.|^$/.test(p) && !path.isAbsolute(p)) ?? at;
      throw filesFail("Refused", `\`${text}\` lets this program write where \`${it}\` is, which decides what is run: it could change its own next run. Grant a folder that holds only data`);
    }
    all.push({ asked, real: found, reads: only !== ".Write", writes });
  }
  return all;
};

// The files of one run. `given`: `grants` (from `filesGrants`), `base`, the folder a path
// starts from, `kept`, files no grant reaches (the project's database), and `room`, how many
// bytes may be written in all, where that has an end.
const makeFiles = (system, { grants, base, kept = [], most = FILES_MOST, room = Infinity }) => {
  const { fs, path, way, windows, mac, never, READ, FOLDER, MAKE, ADD } = system;
  const refused = (why) => filesFail("Refused", why);
  const linked = (name) => refused(`\`${name}\` is a link, or is reached through one, and no link in a granted folder is followed`);

  // The granted folder `name` is in, and the way there from it, worked out on paper. `inside` is
  // the folders of the program's own that it may not leave, each in the one before it.
  const place = (name, inside, writes, listed = false) => {
    let full = base;
    let itself = false;
    [...inside, name].forEach((part, i) => {
      if (part === "") throw refused("an empty path names no file or folder");
      if (part.includes("\0")) throw refused("a path can't hold a zero character");
      const from = full;
      full = path.resolve(from, part);
      if (i > 0 && !filesUnder(path, from, full)) throw refused(`\`${part}\` is outside \`${inside[i - 1]}\``);
      itself = i > 0 && full === from;
    });
    let hidden = false;
    for (const g of grants) {
      if (!(writes ? g.writes : g.reads) || !filesUnder(path, g.asked, full)) continue;
      const parts = path.relative(g.asked, full).split(path.sep).filter((p) => p !== "");
      if (windows && parts.some(filesOdd)) throw refused(`\`${name}\` isn't a name a file has on Windows`);
      // How a Mac writes, on a disk of another system, what can't be in a name there: a dot, too.
      if (mac && /[\uf000-\uf0ff]/.test(parts.join(""))) throw refused(`\`${name}\` has a character in it that some disks take for another`);
      if (parts.length > FILES_DEEP) throw refused(`a path has at most ${FILES_DEEP} folders in it`);
      // A folder with a `cairn.toml` is a project, and what runs next would be held to it.
      if (writes && parts.some((p) => filesFold(p) === "cairn.toml")) throw refused(`\`${name}\` would settle how a project is run, which is for a person to write`);
      if (parts.some(filesHidden)) {
        hidden = true;
        continue;
      }
      const at = path.join(g.real, ...parts);
      if (kept.some((k) => filesDatabaseIs(k, at))) throw refused(`\`${name}\` is the project's database, which only \`Std.Db\` reaches`);
      return { name, real: g.real, parts, itself };
    }
    if (hidden) throw refused(`a name in \`${name}\` starts with a dot, as those of settings and keys do: only a grant that names it reaches it`);
    const whole = path.join(...inside, name).replaceAll("\\", windows ? "/" : "\\");
    const folder = listed ? whole : path.posix.dirname(whole);
    const grant = (f) => `\`Fs.${writes ? "Write" : "Read"}(${/^[./]/.test(f) || path.isAbsolute(f) ? f : `./${f}`})\``;
    // For what is in no folder of its own, only an example: nobody is told to grant the lot.
    throw refused(`this run may not ${writes ? "write" : "read"} \`${whole}\`: ${/^((\.\.?\/?)+|([a-z]:)?\/?)$/i.test(folder) ? `a host grants files by folder, as in ${grant("data")}` : `its host would grant the folder with ${grant(folder)}`}`);
  };

  const same = (a, b) => a.dev === b.dev && a.ino === b.ino;
  // For a folder that is still named by its path: whether what is open is what `full` names,
  // with no link on the way. A Mac's disks take `A.txt` for `a.txt`, as Windows does.
  const direct = async (full) => {
    const real = await fs.realpath(full);
    return path.relative(real, full) === "" || (mac && filesFold(real) === filesFold(full));
  };
  const checked = async (h, full, name) => {
    if (!(await direct(full))) throw linked(name);
    return same(await h.stat({ bigint: true }), await fs.lstat(full, { bigint: true }));
  };

  // Gives `f` a way to spell a name in the folder that `parts` leads to, for as long as it runs.
  // `held` says that the spelling is of the folder that is open; where it isn't, `still` sees
  // that the path names it yet.
  const within = async ({ name, real }, parts, f) => {
    const spelled = (at, held, still) => ({ still, of: (n) => (n === undefined ? at : `${at}${path.sep}${n}`), held });
    const full = path.join(real, ...parts);
    let at = await fs.open(way === "walk" ? real : full, FOLDER | never);
    try {
      if (way === "walk") {
        // Opened by its path, a link above it was followed: this is where it really is.
        if ((await fs.readlink(`/proc/self/fd/${at.fd}`)) !== real) throw linked(name);
        for (const part of parts) {
          const next = await fs.open(`/proc/self/fd/${at.fd}/${part}`, FOLDER | never);
          await at.close();
          at = next;
        }
        return await f(spelled(`/proc/self/fd/${at.fd}`, true));
      }
      const is = await at.stat({ bigint: true });
      if (!is.isDirectory()) throw refused(`\`${name}\` isn't a folder`);
      if (way === "number") {
        // Some disks, as those of other systems, have no such numbers.
        const numbered = `/.vol/${is.dev}/${is.ino}`;
        const found = await fs.stat(numbered, { bigint: true }).catch(() => null);
        if (found !== null && same(is, found)) return await f(spelled(numbered, true));
      }
      const still = async () => {
        if (!(await direct(full)) || !same(is, await fs.lstat(full, { bigint: true }))) throw linked(name);
      };
      await still();
      return await f(spelled(full, false, still));
    } finally {
      await at.close();
    }
  };
  const open = async (folder, n, p, flags, mode) => {
    // A save puts another file in this one's place, which is no attack: it is looked at again.
    for (let again = 0; ; again++) {
      const h = await fs.open(folder.of(n), flags | never, mode);
      let right = false;
      try {
        right = folder.held || (await checked(h, folder.of(n), p.name));
      } finally {
        if (!right) await h.close();
      }
      if (right) return h;
      if (again === 20 || flags === MAKE) throw linked(p.name);
    }
  };
  const last = (p) => p.parts[p.parts.length - 1];
  const above = (p, f) =>
    within(p, p.parts.slice(0, -1), async (folder) => {
      // The database again, and the files SQLite keeps beside it, in a folder with two names.
      for (const k of kept) {
        const beside = await fs.stat(path.dirname(k), { bigint: true }).catch(() => null);
        if (beside !== null && filesDatabaseIs(path.basename(k), last(p)) && same(beside, await fs.stat(folder.of(), { bigint: true }))) throw refused(`\`${p.name}\` is the project's database, which only \`Std.Db\` reaches`);
      }
      return f(folder);
    });

  // That a file is one, and not the database under another name.
  const plain = async (p, s) => {
    if (s.isDirectory()) throw refused(`\`${p.name}\` is a folder`);
    if (s.isSymbolicLink()) throw linked(p.name);
    if (!s.isFile()) throw refused(`\`${p.name}\` isn't a file`);
    for (const k of kept) {
      const other = await fs.stat(k, { bigint: true }).catch(() => null);
      if (other !== null && same(other, s)) throw refused(`\`${p.name}\` is the project's database, which only \`Std.Db\` reaches`);
    }
  };
  // Opens a file, sees that it is one, and closes it whatever `f` does.
  const file = async (p, flags, f) => {
    if (p.parts.length === 0) throw refused(`\`${p.name}\` is a folder`);
    const h = await above(p, (folder) => open(folder, last(p), p, flags, 0o666));
    let kept = false;
    try {
      const s = await h.stat({ bigint: true });
      await plain(p, s);
      const got = await f(h, s);
      kept = got === h;
      return got;
    } finally {
      if (!kept) await h.close();
    }
  };
  // A file may grow while it is read, and some say they are empty and aren't.
  const all = async (h, size) => {
    const pieces = [];
    let n = 0;
    for (let next = Math.min(Number(size), most) + 1; ; next = 65_536) {
      const { bytesRead, buffer } = await h.read(new Uint8Array(next), 0, next, null);
      if (bytesRead === 0) break;
      n += bytesRead;
      if (n > most) throw filesFail("TooLarge", `${most}`);
      pieces.push(buffer.subarray(0, bytesRead));
    }
    if (pieces.length === 1) return pieces[0];
    const out = new Uint8Array(n);
    let at = 0;
    for (const p of pieces) {
      out.set(p, at);
      at += p.length;
    }
    return out;
  };
  const text = (decoder, bytes, more, name) => {
    try {
      return decoder.decode(bytes, more);
    } catch {
      throw filesFail("NotText", name);
    }
  };
  const put = async (h, bytes) => {
    if ((room -= bytes.length) < 0) throw filesFail("Failed", "this has written as much as it may");
    for (let at = 0; at < bytes.length; ) at += (await h.write(bytes, at, bytes.length - at, null)).bytesWritten;
  };
  const sized = (content) => {
    const bytes = typeof content === "string" ? new TextEncoder().encode(content) : content;
    if (bytes.length > most) throw filesFail("TooLarge", `${most}`);
    return bytes;
  };

  const readers = new Map();
  // Whoever asked has given up, and may have asked for something else since: nothing is changed
  // for them any more.
  const wanted = (signal) => {
    if (signal?.aborted) throw filesFail("Failed", "it was given up on");
  };
  const does = {
    __proto__: null,
    bytes: (name, inside) => file(place(name, inside, false), READ, (h, s) => (s.size > BigInt(most) ? CorePromise.reject(filesFail("TooLarge", `${most}`)) : all(h, s.size))),
    text: async (name, inside) => text(new TextDecoder("utf-8", { fatal: true }), await does.bytes(name, inside), undefined, name),
    // A file a piece at a time: `id` is what `lines` is asked for more with, until it gives
    // `null`.
    open: async (name, inside, id) => {
      const h = await file(place(name, inside, false), READ, (it) => it);
      readers.set(id, { h, name, decoder: new TextDecoder("utf-8", { fatal: true }), rest: "", done: false });
    },
    lines: async (id) => {
      const r = readers.get(id);
      if (r === undefined) return null;
      try {
        while (!r.done) {
          const { bytesRead, buffer } = await r.h.read(new Uint8Array(65_536), 0, 65_536, null);
          r.done = bytesRead === 0;
          const got = (r.rest + text(r.decoder, buffer.subarray(0, bytesRead), { stream: !r.done }, r.name)).split("\n");
          r.rest = got.pop();
          if (r.rest.length > FILES_LINE || got.some((l) => l.length > FILES_LINE)) throw filesFail("TooLarge", `${FILES_LINE}`);
          if (r.done && r.rest !== "") got.push(r.rest);
          if (got.length > 0) return got.map((l) => (l.endsWith("\r") ? l.slice(0, -1) : l));
        }
      } catch (e) {
        await does.close(id);
        throw filesFailure(e, r.name);
      }
      await does.close(id);
      return null;
    },
    close: async (id) => {
      const r = readers.get(id);
      readers.delete(id);
      await r?.h.close();
    },
    // The names in a folder, in order, a folder's with a `/` after it. Links are left out, and
    // names that start with a dot, since neither would be opened.
    list: (name, inside) => {
      const p = place(name, inside, false, true);
      return within(p, p.parts, async (folder) => {
        const names = [];
        for await (const e of await fs.opendir(folder.of())) {
          if (filesHidden(e.name) || !(e.isFile() || e.isDirectory())) continue;
          if (names.push(e.isDirectory() ? `${e.name}/` : e.name) > FILES_NAMES) throw filesFail("TooLarge", `${FILES_NAMES}`);
        }
        await folder.still?.();
        return names.sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
      });
    },
    // `[size, when it changed, whether it is a folder]`, each a number as `long` has it, or
    // `null` where there is nothing.
    info: async (name, inside) => {
      const p = place(name, inside, false);
      const said = (s) => [s.isDirectory() ? 0n : s.size, s.mtimeMs, s.isDirectory() ? 1n : 0n];
      try {
        if (p.parts.length === 0) return await within(p, [], async (folder) => said(await fs.stat(folder.of(), { bigint: true })));
        return await above(p, async (folder) => {
          const s = await fs.lstat(folder.of(last(p)), { bigint: true });
          if (!s.isDirectory()) await plain(p, s);
          return said(s);
        });
      } catch (e) {
        if (e?.code === "ENOENT") return null;
        throw e;
      }
    },
    // Written beside its place, then given its name: whoever reads it finds the old one or the
    // new one, whole.
    write: async (name, inside, content, signal) => {
      const p = place(name, inside, true);
      if (p.parts.length === 0 || p.itself) throw refused(`\`${name}\` is a folder`);
      const bytes = sized(content);
      await above(p, async (folder) => {
        const was = await fs.lstat(folder.of(last(p)), { bigint: true }).catch((e) => (e?.code === "ENOENT" ? null : CorePromise.reject(e)));
        if (was !== null) {
          await plain(p, was);
          // Another takes its place, which asks nothing of the file itself: one that is only
          // for reading stays as it is.
          await fs.access(folder.of(last(p)), 2);
        }
        const mode = was === null ? 0o666 : Number(was.mode & 0o777n);
        const part = `.cairn-${globalThis.crypto.randomUUID()}.partial`;
        const h = await open(folder, part, p, MAKE, mode);
        try {
          try {
            await put(h, bytes);
            // The one it takes the place of may be kept from others by more than the usual.
            if (was !== null && !windows) await h.chmod(mode);
          } finally {
            await h.close();
          }
          wanted(signal);
          await fs.rename(folder.of(part), folder.of(last(p)));
        } catch (e) {
          await fs.unlink(folder.of(part)).catch(() => {});
          throw e;
        }
      });
    },
    append: async (name, inside, content, signal) => {
      const p = place(name, inside, true);
      if (p.itself) throw refused(`\`${name}\` is a folder`);
      const bytes = sized(content);
      const add = (flags) => file(p, flags, (h) => put(h, bytes));
      for (;;) {
        wanted(signal);
        try {
          return await add(ADD);
        } catch (e) {
          if (e?.code !== "ENOENT") throw e;
        }
        try {
          return await add(MAKE);
        } catch (e) {
          // Made meanwhile, by another: it is added to after all.
          if (e?.code !== "EEXIST") throw e;
        }
      }
    },
    folder: async (name, inside, signal) => {
      const p = place(name, inside, true);
      for (let i = 0; i < p.parts.length; i++) {
        wanted(signal);
        await within(p, p.parts.slice(0, i), (folder) => fs.mkdir(folder.of(p.parts[i])).catch((e) => (e?.code === "EEXIST" ? undefined : CorePromise.reject(e))));
      }
      // A file or a link of that name was there already.
      await within(p, p.parts, () => {});
    },
    remove: async (name, inside, signal) => {
      const p = place(name, inside, true);
      if (p.parts.length === 0) throw refused(`\`${name}\` is the folder this run was granted`);
      if (p.itself) throw refused(`\`${name}\` is \`${inside.at(-1)}\` itself, which nothing in it takes away`);
      await above(p, async (folder) => {
        const at = folder.of(last(p));
        const s = await fs.lstat(at, { bigint: true });
        if (!s.isDirectory()) await plain(p, s);
        wanted(signal);
        if (s.isDirectory()) return await fs.rmdir(at);
        await fs.unlink(at);
      });
    },
    end: async () => {
      for (const id of [...readers.keys()]) await does.close(id);
    },
  };
  // A failure is told in the program's words, and whatever it is given is text.
  const out = { __proto__: null };
  for (const what of Object.keys(does)) {
    out[what] = async (...args) => {
      try {
        return await does[what](...args);
      } catch (e) {
        throw filesFailure(e, typeof args[0] === "string" ? args[0] : "");
      }
    };
  }
  return out;
};

// What decides how a program is run: in the folder its paths start from, whoever starts it, and
// in a project's, which is any folder with a `cairn.toml`, above that one or above a granted one.
const FILES_OURS = ["cairn.toml", "package.json", "package-lock.json", "node_modules", ".git"];
const FILES_PROJECT = [...FILES_OURS, "src", "tests", "db", "AGENTS.md"];

// The database a manifest names, whose text is a line for each setting, and the JavaScript it
// hands the project's program. What the compiler takes for a space, U+0085, is one here.
const filesNamed = (manifest) => {
  const said = { database: undefined, modules: [] };
  let table;
  for (const line of manifest.replaceAll("\u0085", " ").split("\n")) {
    table = /^\s*\[([^\]]*)\]/.exec(line)?.[1].trim() ?? table;
    const [, name, value] = /^\s*("[^"]*"|[^\s="]+)\s*=\s*"([^"]*)"/.exec(line) ?? [];
    if (table === "database" && name === "file") said.database ??= value;
    if (table === "modules" && name !== undefined) said.modules.push(value);
  }
  return said;
};

// The files of one run, from what its host gave: `{ folder, program }`, the folder a path
// starts from and what else decides how the program is run. What a grant names is found here, once,
// before anything of the program runs. `mine` is this loader's own file.
const filesReady = async (granted, given, database, mine) => {
  const own = (o, name) => (o !== null && typeof o === "object" && Object.hasOwn(o, name) ? o[name] : undefined);
  // @region files-test: a test's own folder, which no program's loader makes.
  if (own(given, "test") !== undefined) return { later: () => filesInTest(given) };
  // @end files-test
  if (typeof process === "undefined" || typeof process.versions?.node !== "string") throw filesFail("Refused", "this program uses files, and this host has none for it");
  const plain = granted.find((g) => /^Fs(\.Read|\.Write)?$/.test(g));
  if (plain !== undefined) throw filesFail("Refused", `\`${plain}\` is granted by folder: \`${plain}(./data)\``);
  const wanted = granted.filter((g) => /^Fs(\.Read|\.Write)?\(/.test(g));
  const system = await filesSystem();
  const { fs, path } = system;
  const { fileURLToPath } = await import("node:url");
  // Its host may say one as an `import` has it.
  const where = (p, from) => (`${p}`.startsWith("file:") ? fileURLToPath(p) : path.resolve(from, `${p}`));
  const base = where(own(given, "folder") ?? ".", "");
  const run = (own(given, "program") ?? []).map((p) => where(p, base));
  // A loader may have come from no file at all.
  if (mine.startsWith("file:")) run.push(fileURLToPath(mine));
  const programs = [...FILES_OURS.map((p) => path.join(base, p)), ...run];
  const kept = [];
  const keep = async (root, file) => {
    // A grant may cover more ways to a file than its own: as written, and as it really is.
    const at = path.resolve(root, file);
    kept.push(at, path.join(await fs.realpath(path.dirname(at)).catch(() => path.dirname(at)), path.basename(at)), await fs.realpath(at).catch(() => at));
  };
  const file = own(database, "file");
  if (typeof file === "string") await keep(own(database, "root") ?? base, file);
  const seen = new Set();
  for (const start of [base, ...run.map((p) => path.dirname(p)), ...wanted.map((g) => path.resolve(base, g.slice(g.indexOf("(") + 1, -1)))]) {
    for (let at = await fs.realpath(start).catch(() => start), up; !seen.has(at); at = up) {
      seen.add(at);
      up = path.dirname(at);
      const manifest = await fs.readFile(path.join(at, "cairn.toml"), "utf8").catch(() => null);
      if (manifest === null) continue;
      const { database: file, modules } = filesNamed(manifest);
      programs.push(...[...FILES_PROJECT, ...modules].map((p) => path.join(at, p)));
      if (file !== undefined) await keep(at, file);
    }
  }
  const all = await filesImported(system, programs);
  const grants = await filesGrants(system, wanted, base, all.programs, all.places);
  return { system, given: { grants, base, kept } };
};

// @region files-tests: left out with the files-test region.
// A test's files (decision 0132): an empty folder of its own, made where the runner keeps what
// it takes away afterwards, with a copy of the project's `tests/files` in it. Nothing outside
// it is read or written, whatever the run was granted.
const filesInTest = async ({ test, under }) => {
  const system = await filesSystem();
  const { fs, path } = system;
  const { fileURLToPath } = await import("node:url");
  const base = await fs.realpath(await fs.mkdtemp(path.join(fileURLToPath(under), "files-")));
  const own = await fs.realpath(test);
  const from = path.join(own, "tests", "files");
  const real = await fs.realpath(from).catch(() => null);
  if (real !== null) {
    if (path.relative(real, from) !== "") throw filesFail("Refused", "`tests/files` is a link, or is reached through one, and a test's files are the project's own");
    const copied = async (p) => {
      const s = await fs.lstat(p);
      return s.isFile() || s.isDirectory();
    };
    if ((await fs.stat(from)).isDirectory()) await fs.cp(from, base, { recursive: true, filter: copied });
  }
  return makeFiles(system, { grants: [{ asked: base, real: base, reads: true, writes: true }], base, room: 256 * 1024 * 1024 });
};
// @end files-tests

// `Std.Fs`'s own module. Which folder is asked for is held to the run's grants at each call.
const OWN_FILES = {
  __proto__: null,
  needs: null,
  exports: (hooks) => {
    let files = hooks.files.given && makeFiles(hooks.files.system, hooks.files.given);
    // @region files-late: left out with the files-test region.
    // Made when a test first asks for one: most tests of a file never do.
    if (hooks.files.later !== undefined) {
      let made;
      const late = (what) => async (...args) => (await (made ??= hooks.files.later()))[what](...args);
      files = { __proto__: null };
      for (const what of ["text", "bytes", "open", "lines", "close", "list", "info", "write", "append", "folder", "remove"]) files[what] = late(what);
      files.end = async () => (await made)?.end();
    }
    // @end files-late
    const { text, bytes, lines, close, list, info, write, append, folder, remove } = files;
    // Whoever reads a file a piece at a time takes a number, holds it, and only then opens the
    // file: they may be gone before it is open, and it is closed all the same.
    const readers = new Set();
    let ids = 0;
    const reader = () => {
      readers.add(++ids);
      return ids;
    };
    const open = async (name, inside, id) => {
      await files.open(name, inside, id);
      if (!readers.has(id)) await close(id);
    };
    // Never settled: the file is closed when whoever reads it is done, however that ends.
    const hold = (id, signal) =>
      new CorePromise(() => {
        const gone = () => {
          readers.delete(id);
          close(id);
        };
        if (signal.aborted) gone();
        else signal.addEventListener("abort", gone, { once: true });
      });
    hooks.atEnd(() => {
      readers.clear();
      return files.end();
    });
    return { __proto__: null, text, bytes, reader, open, lines, hold, list, info, write, append, folder, remove };
  },
};
// @end files

export { filesSystem, filesGrants, filesImported, makeFiles, filesReady };
