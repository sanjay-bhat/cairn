// `Std.Fs`'s host half (decision 0132): files in the folders a run was granted, and nowhere
// else. The loader joins this file to itself, and loses its `export` line and the
// `files-alone` region, whose names it has.
//
// Between a look at where a path leads and the opening of it, another program can put a link
// in its place. So no link in a granted folder is followed, not one that stays inside either.
// The folder a file is in is opened, and then named by what is open and not by its path, which
// is what the systems' `openat` family is for and Node has no way to call:
//   Linux     each folder on the way in turn, through `/proc/self/fd/<the last>`.
//   macOS     at once, since `O_NOFOLLOW_ANY` refuses a link anywhere in a path. Then it is
//             `/.vol/<disk>/<number>`, which stays that folder whatever is put in its place.
//   Others    by its path, after all, and what was opened is compared with what the path names
//             before a byte is read or written. Another program, at the right moment, could have
//             an empty file or folder made elsewhere, or a file taken away.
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
    case "EEXIST":
      return filesFail("Exists", name);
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
      return filesFail("Refused", `${at} is a folder with something in it`);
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
const filesFold = (p) => p.normalize("NFC").toLowerCase();

// The folders of `grants`, each `Fs.Read(./data)`, `Fs.Write(./out)` or `Fs(./both)`, found
// from `base`. One that a program could write to may hold none of `programs`, which decide
// what the next run does: the manifest, the sources, the migrations.
const filesGrants = async (system, grants, base, programs = []) => {
  const { fs, path } = system;
  const out = [];
  const real = [];
  for (const p of programs) {
    try {
      real.push(await fs.realpath(path.resolve(base, p)));
    } catch {
      real.push(path.resolve(base, p));
    }
  }
  for (const text of grants) {
    const [, only, folder] = /^Fs(\.Read|\.Write)?\(([^]+)\)$/.exec(text);
    const asked = path.resolve(base, folder);
    let found;
    try {
      found = await fs.realpath(asked);
      if (!(await fs.stat(found)).isDirectory()) throw filesFail("Refused", `\`${text}\` names a file: grant the folder it is in`);
    } catch (e) {
      throw filesOurs.has(e) ? e : filesFail("Refused", `there is no folder for \`${text}\` to grant`);
    }
    const writes = only !== ".Read";
    if (writes && real.some((p) => filesUnder(path, found, p) || filesUnder(path, p, found))) {
      throw filesFail("Refused", `\`${text}\` holds the program itself, or what decides how it is run: a program that could write there could change its own next run. Grant a folder that holds only data`);
    }
    out.push({ asked, real: found, reads: only !== ".Write", writes });
  }
  return out;
};

// The files of one run. `given`: `grants` (from `filesGrants`), `base`, the folder a path
// starts from, and `kept`, files no grant reaches: the project's database.
const makeFiles = (system, { grants, base, kept = [], most = FILES_MOST }) => {
  const { fs, path, way, windows, never, READ, FOLDER, MAKE, ADD } = system;
  const refused = (why) => filesFail("Refused", why);
  const linked = (name) => refused(`\`${name}\` is a link, or is reached through one, and no link in a granted folder is followed`);

  // The granted folder `name` is in, and the way there from it, worked out on paper. `within` is
  // the folder of the program's own that it may not leave, or "".
  const place = (name, within, writes) => {
    if (name === "") throw refused("an empty path names no file");
    if (name.includes("\0")) throw refused("a path can't hold a zero character");
    const from = path.resolve(base, within);
    const full = path.resolve(from, name);
    if (within !== "" && !filesUnder(path, from, full)) throw refused(`\`${name}\` is outside \`${within}\``);
    let hidden = false;
    for (const g of grants) {
      if (!(writes ? g.writes : g.reads) || !filesUnder(path, g.asked, full)) continue;
      const parts = path.relative(g.asked, full).split(path.sep).filter((p) => p !== "");
      if (windows && parts.some(filesOdd)) throw refused(`\`${name}\` isn't a name a file has on Windows`);
      if (parts.some((p) => p.startsWith("."))) {
        hidden = true;
        continue;
      }
      const at = filesFold(path.join(g.real, ...parts));
      if (kept.some((k) => at.startsWith(filesFold(k)))) throw refused(`\`${name}\` is the project's database, which only \`Std.Db\` reaches`);
      return { name, real: g.real, parts };
    }
    if (hidden) throw refused(`a name in \`${name}\` starts with a dot, as those of settings and keys do: only a grant that names it reaches it`);
    const folder = path.dirname(name);
    throw refused(`this run may not ${writes ? "write" : "read"} \`${name}\`: its host would grant the folder with \`Fs.${writes ? "Write" : "Read"}(${/^[./]/.test(folder) || path.isAbsolute(folder) ? folder : `./${folder}`})\``);
  };

  const same = (a, b) => a.dev === b.dev && a.ino === b.ino;
  // For a folder that is still named by its path: whether what is open is what `full` names,
  // with no link on the way.
  const checked = async (h, full, name) => {
    if (path.relative(await fs.realpath(full), full) !== "") throw linked(name);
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
        if (path.relative(await fs.realpath(full), full) !== "" || !same(is, await fs.lstat(full, { bigint: true }))) throw linked(name);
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
  const above = (p, f) => within(p, p.parts.slice(0, -1), f);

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
    for (let at = 0; at < bytes.length; ) at += (await h.write(bytes, at, bytes.length - at, null)).bytesWritten;
  };
  const sized = (content) => {
    const bytes = typeof content === "string" ? new TextEncoder().encode(content) : content;
    if (bytes.length > most) throw filesFail("TooLarge", `${most}`);
    return bytes;
  };

  const readers = new Map();
  let ids = 0;
  const does = {
    __proto__: null,
    bytes: (name, inside) => file(place(name, inside, false), READ, (h, s) => (s.size > BigInt(most) ? CorePromise.reject(filesFail("TooLarge", `${most}`)) : all(h, s.size))),
    text: async (name, inside) => text(new TextDecoder("utf-8", { fatal: true }), await does.bytes(name, inside), undefined, name),
    // A file a piece at a time: a number to ask `lines` for more with, until it gives `null`.
    open: async (name, inside) => {
      const h = await file(place(name, inside, false), READ, (it) => it);
      readers.set(++ids, { h, name, decoder: new TextDecoder("utf-8", { fatal: true }), rest: "", done: false });
      return ids;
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
      const p = place(name, inside, false);
      return within(p, p.parts, async (folder) => {
        const names = [];
        for await (const e of await fs.opendir(folder.of())) {
          if (e.name.startsWith(".") || !(e.isFile() || e.isDirectory())) continue;
          if (names.push(e.isDirectory() ? `${e.name}/` : e.name) > FILES_NAMES) throw filesFail("TooLarge", `${FILES_NAMES}`);
        }
        await folder.still?.();
        return names.sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
      });
    },
    // `[size, when it changed, whether it is a folder]`, or `null` where there is nothing.
    info: async (name, inside) => {
      const p = place(name, inside, false);
      const said = (s) => [s.isDirectory() ? 0n : s.size, s.mtimeMs, s.isDirectory()];
      try {
        if (p.parts.length === 0) return said(await fs.stat(p.real, { bigint: true }));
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
    write: async (name, inside, content) => {
      const p = place(name, inside, true);
      if (p.parts.length === 0) throw refused(`\`${name}\` is a folder`);
      const bytes = sized(content);
      await above(p, async (folder) => {
        const was = await fs.lstat(folder.of(last(p)), { bigint: true }).catch((e) => (e?.code === "ENOENT" ? null : CorePromise.reject(e)));
        if (was !== null) await plain(p, was);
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
          await fs.rename(folder.of(part), folder.of(last(p)));
        } catch (e) {
          await fs.unlink(folder.of(part)).catch(() => {});
          throw e;
        }
      });
    },
    append: async (name, inside, content) => {
      const p = place(name, inside, true);
      const bytes = sized(content);
      const add = (flags) => file(p, flags, (h) => put(h, bytes));
      for (;;) {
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
    folder: async (name, inside) => {
      const p = place(name, inside, true);
      for (let i = 0; i < p.parts.length; i++) {
        await within(p, p.parts.slice(0, i), (folder) => fs.mkdir(folder.of(p.parts[i])).catch((e) => (e?.code === "EEXIST" ? undefined : CorePromise.reject(e))));
      }
      // A file or a link of that name was there already.
      await within(p, p.parts, () => {});
    },
    remove: async (name, inside) => {
      const p = place(name, inside, true);
      if (p.parts.length === 0) throw refused(`\`${name}\` is the folder this run was granted`);
      await above(p, async (folder) => {
        const at = folder.of(last(p));
        const s = await fs.lstat(at, { bigint: true });
        if (s.isDirectory()) return await fs.rmdir(at);
        await plain(p, s);
        await fs.unlink(at);
      });
    },
    // A folder of the program's own, as `inside` for the rest: worked out, not opened.
    inside: (name, inside) => {
      const from = path.resolve(base, inside);
      const full = path.resolve(from, name);
      if (name === "" || name.includes("\0")) throw refused("that names no folder");
      if (inside !== "" && !filesUnder(path, from, full)) throw refused(`\`${name}\` is outside \`${inside}\``);
      const at = path.relative(base, full);
      return at === "" ? "." : at.startsWith("..") ? full : at;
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
// @end files

export { filesSystem, filesGrants, makeFiles };
