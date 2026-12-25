// The host's half of `Std.Db` (decision 0113): SQLite, through Node's own `node:sqlite`.
//
// The module it serves isn't trusted. Its `cairn.db` section holds a numbered list of
// statements, and it calls them by number, so no import takes SQL. But the section came with
// the module, so it may lie: what a statement does is what SQLite says it does, when it is
// prepared under an authorizer that allows only what the run was granted. Every statement is
// prepared before the program is handed anything.
//
// The loader joins this file to itself. What it needs of the host is `hooks`:
//   hooks.granted(capability)   whether the run was granted it
//   hooks.panic(text)           ends the program
//   hooks.atEnd(f)              calls `f` when the run is over, however it ends
//   hooks.db                    undefined for a project with no database, or
//     { file, root,             the database's file, and the project's folder it must be in
//       section,                the module's `cairn.db`, parsed
//       open,                   gives `node:sqlite`, or its class (`Database`, once `DatabaseSync`)
//       memory,                 for a test: the project's migrations, `[{ number, name, text }]`,
//                               instead of `file`. The same array for each test is quicker.
//       wait }                  how long a statement waits for its turn, in milliseconds (5,000)
//
// Every failure is an `Error` whose `name` is the case of `DbError` and whose `message` is
// what the case carries. No message holds a value, a path or a statement's text.
//
// `db-sqlite.mjs` is the other half, before this one. Joined to the loader, both lose their
// `import` and `export` lines and the `db-alone` region, whose names the loader has.
import { apply, isInteger, CorePromise, dbTimer, dbUntimer, dbNow, DB_ROWS, DB_BYTES, DB_WAIT, DB_LIMITS, DB_AGAIN, DB_FUNCTIONS, DB_DOES, dbError, dbRefused, dbSays, dbFailure, dbValues, dbWrite, dbBytes, dbSection, DB_NONE, dbPlace, dbPatient, dbConnect, dbState, dbPending, dbApply, dbMigrationGuard, dbFiles, dbClass, dbDriver, dbInMemory } from "./db-sqlite.mjs";

// @region db-alone: what the loader has already, under the same name.
const getRandom = globalThis.crypto?.getRandomValues?.bind(globalThis.crypto);
// @end db-alone

// @region db: left out of a module that binds none of `cairn:db`.
// ---- A program's database ----

/** `cairn:db` for one instance of a program, and `close`, for when its run is over. */
const makeDb = (hooks) => {
  let c = null;
  let statements = [];
  let writes = false;
  let version = 0n;
  let over = false;
  let opening = null;
  const ended = () => over;
  const wait = () => hooks.db?.wait ?? DB_WAIT;

  // Each `Db` the program holds, by its number: the connection, or a transaction, whose
  // `parent` is the one it was begun on. The numbers are random, so one from another
  // instance, or a guess, is none of these.
  const nodes = new Map();
  const node = (parent) => {
    const pick = new Uint32Array(1);
    do getRandom(pick);
    while ((pick[0] >>>= 1) === 0 || nodes.has(pick[0]));
    const n = { id: pick[0], parent, depth: parent === null ? 0 : parent.depth + 1, child: null, waiting: new Set(), used: false, ending: false, lost: false };
    nodes.set(n.id, n);
    return n;
  };
  const find = (id) => {
    const n = nodes.get(id);
    if (over || n === undefined || n.ending) throw dbRefused("that `Db` isn't open: a transaction's ends with it");
    n.used = true;
    return n;
  };
  const drop = (n) => {
    nodes.delete(n.id);
    n.ending = true;
    // Whoever waited for a transaction inside this one is told that this one is over too.
    for (const wake of [...n.waiting]) wake();
    if (n.parent === null) return;
    n.parent.child = null;
    pass(n.parent);
  };
  // Wakes the one that has waited longest. When it has had its turn it wakes the next, unless
  // it began a transaction. To wake them all, for the first to begin one and the rest to
  // sleep again, made 4,000 transactions take 5.6 seconds.
  const pass = (n) => {
    if (n.child !== null) return;
    for (const wake of n.waiting) return wake();
  };

  // Everything that waits now, so that the end of the run leaves no timer behind.
  const sleeping = new Set();
  const sleep = (ms, among, signal) =>
    new CorePromise((resolve) => {
      const wake = () => {
        dbUntimer(timer);
        sleeping.delete(wake);
        among?.delete(wake);
        signal?.removeEventListener("abort", wake);
        resolve();
      };
      const timer = dbTimer(wake, ms);
      sleeping.add(wake);
      among?.add(wake);
      signal?.addEventListener("abort", wake);
    });

  // Runs `job` on a `Db` when it is that one's turn. While a transaction begun on it is open
  // it isn't: there is one connection, so a statement run then would be part of the
  // transaction. And while another process holds the lock, it is asked for again. The turn
  // is looked at after every wait, with nothing between that and `job`.
  const inTurn = async (id, signal, job, table) => {
    const n = find(id);
    try {
      return await turn(id, signal, job, table);
    } finally {
      pass(n);
    }
  };
  const turn = async (id, signal, job, table) => {
    const until = dbNow() + wait();
    let tries = 0;
    for (;;) {
      const n = find(id);
      if (signal?.aborted) throw dbError("Busy");
      if (n.child === null) {
        if (n.lost || (n.depth > 0 && !c.made.isTransaction)) throw lose(n);
        try {
          return job(n);
        } catch (e) {
          const why = explain(e, table);
          // Some failures end the whole transaction (a full disk, `insert or rollback`). What
          // came next would then be saved by itself, with nothing to undo it.
          if (n.depth > 0 && !c.made.isTransaction) lose(n);
          if (why.name !== "Busy" || dbNow() >= until) throw why;
        }
        pass(n);
        await sleep(Math.min(DB_AGAIN[tries++] ?? 50, Math.max(until - dbNow(), 0)), null, signal);
      } else {
        const left = until - dbNow();
        if (left <= 0) throw dbError("Busy");
        await sleep(left, n.waiting, signal);
      }
    }
  };
  const lose = (n) => {
    for (let at = n; at.parent !== null; at = at.parent) at.lost = true;
    return dbError("Failed", "the database ended this transaction by itself, and nothing in it was saved");
  };
  const explain = (e, table) => {
    const why = dbFailure(e, table);
    // Prepared once already, so if it can't be read now the tables aren't the same.
    if (e?.errcode === 1) {
      try {
        if (c.ask("pragma schema_version")[0][0] !== version) return dbError("WrongSchema", "the database's tables changed while the program ran");
      } catch {
        // Someone holds the lock: then there is only the first failure to tell.
      }
    }
    return why;
  };

  // ---- Opening ----

  // What the authorizer saw while a statement was prepared: whether it is one that reads or
  // writes rows at all, and which tables it writes.
  let tables = new Set();
  let seen = null;
  const guard = (does, a, b, base) => {
    if (seen !== null) seen.rows = true;
    switch (does) {
      case DB_DOES.select:
        return true;
      case DB_DOES.function:
        return DB_FUNCTIONS.has(b);
      case DB_DOES.read:
        return (tables.has(a) || a === "json_each") && (base === "main" || !base);
      case DB_DOES.insert:
      case DB_DOES.update:
      case DB_DOES.delete:
        if (!writes || base !== "main" || !tables.has(a)) return false;
        if (seen !== null) seen.table ??= a;
        return true;
    }
    // Everything else: `attach`, `pragma`, making or changing a table, a transaction of the
    // program's own, a temporary table, `with recursive`, and what SQLite adds next.
    return false;
  };

  // Prepares a statement and holds what the section says of it against what SQLite does.
  const prepare = (s, i) => {
    const refused = (why) => dbRefused(`the program's statement ${i} ${why}`);
    if (s.sql.includes("\0")) throw refused("has a zero character in it");
    seen = { rows: false, table: undefined };
    let made, whole, columns;
    try {
      made = c.prepare(s.sql);
      // Nothing was asked: nothing but a comment, or `vacuum into`, which asks when it runs.
      // First, since Deno crashes when it is asked about a statement that isn't one.
      if (!seen.rows) throw refused("isn't a `select`, `insert`, `update` or `delete`");
      whole = made.sourceSQL;
      columns = made.columns().length;
    } catch (e) {
      // Node 24.24 won't prepare a text with nothing in it, and gives no number for that.
      if (e.errcode === undefined && e.code === "ERR_INVALID_ARG_VALUE") throw refused("isn't a `select`, `insert`, `update` or `delete`");
      if (e.errcode === 23) throw refused("does something this run isn't granted, or no program may");
      const why = dbFailure(e);
      throw why.name === "Failed" ? refused(`can't be prepared: ${dbSays(e)}`) : why.name === "TooLarge" ? refused("is too long") : why;
    }
    const { table } = seen;
    seen = null;
    // SQLite reads up to the first `;` and says nothing of what follows it.
    if (whole !== s.sql) throw refused("is more than one statement");
    if ((table !== undefined) !== s.writes) throw refused(s.writes ? "says it writes, and it reads" : "says it reads, and it writes");
    if (columns !== s.columns.length) throw refused("gives other columns than the program says");
    // A parameter given no value is null, in silence. How many there are SQLite tells only by
    // refusing one too many: a text too long to bind is refused before anything runs, for
    // its length where there is a parameter, and for its place where there isn't.
    const count = s.params.length;
    if (tooFar(made, count + 1) !== 25 || (count > 0 && tooFar(made, count) !== 18)) throw refused("has other parameters than the program says");
    s.made = made;
    s.table = table;
  };
  const tooFar = (made, place) => {
    const values = Array(place).fill(null);
    // SQLite takes no limit under 30.
    values[place - 1] = " ".repeat(64);
    c.made.limits.length = 32;
    try {
      made.get(...values);
    } catch (e) {
      return e?.errcode;
    } finally {
      c.made.limits.length = DB_LIMITS.length;
    }
    return undefined;
  };

  const connect = async () => {
    const given = hooks.db;
    if (given === undefined || given === null) throw dbError("Unavailable", "this program's host gives it no database");
    const section = dbSection(given.section);
    const Database = dbClass(await dbDriver(given.open));
    writes = hooks.granted("Db.Write");
    const options = { reads: !writes, limits: DB_LIMITS, guard, keys: true };
    let made;
    // @region db-memory: left out with the db-test region.
    if (given.memory) made = await dbInMemory(Database, given.memory, options);
    // @end db-memory
    if (made === undefined) {
      const place = await dbPlace(given.file, given.root, false);
      made = await dbPatient(wait(), () => dbConnect(Database, place.path, options), ended);
    }
    try {
      const state = await dbPatient(wait(), () => dbState(made), ended);
      const pending = await dbPending(state, section.migrations);
      if (pending.length > 0) throw dbError("WrongSchema", `the database is without migration ${pending[0].number}: \`cairn db migrate --apply\` applies it`);
      if (over) throw dbRefused("the run is over");
      c = made;
      // The migrations' own, and no other's. A virtual table runs code of its own.
      tables = new Set(state.made.filter((r) => r[0] === "table" && !/^\s*create\s+virtual\b/i.test(r[3])).map((r) => r[1]));
      await dbPatient(wait(), () => {
        version = made.ask("pragma schema_version")[0][0];
        section.statements.forEach(prepare);
      }, ended);
      if (over) throw dbRefused("the run is over");
    } catch (e) {
      c = null;
      made.close();
      throw dbFailure(e);
    } finally {
      seen = null;
    }
    statements = section.statements;
    return node(null).id;
  };

  const open = async () => {
    if (!hooks.granted("Db.Read")) hooks.panic("opening the database needs `Db.Read`, which this program's host doesn't grant");
    if (over) throw dbRefused("the run is over");
    // One connection for the run: asked again, it is the same `Db`.
    try {
      return await (opening ??= connect());
    } catch (e) {
      opening = null;
      throw e;
    }
  };

  // ---- Statements ----

  const statement = (i) => {
    if (!isInteger(i) || i < 0 || i >= statements.length) throw dbRefused("the program has no such statement");
    return statements[i];
  };

  // The rows of a statement as JSON texts, no more than `most`, each read and written before
  // the next, so that an answer too large is stopped where it becomes one.
  const rows = (s, values, most) => {
    const out = [];
    let bytes = 2;
    const it = apply(s.made.iterate, s.made, values);
    try {
      while (out.length < most) {
        const { done, value } = it.next();
        if (done) break;
        if (out.length === DB_ROWS) throw dbError("TooLarge", `${DB_ROWS}`);
        let text = "";
        for (let i = 0; i < s.columns.length; i++) {
          const piece = s.columns[i].before + dbWrite(s.columns[i], value[i]);
          bytes += dbBytes(piece);
          if (bytes > DB_BYTES) throw dbError("TooLarge", `${DB_BYTES}`);
          text += piece;
        }
        bytes += 2;
        out.push(`${text}}`);
      }
    } finally {
      // Puts the statement back at its start: one left halfway holds the lock.
      it.return?.();
    }
    return out;
  };
  // A statement that writes and gives rows has written all of them by the first it gives. If
  // the answer is then too large, or a row isn't what it should be, the writing is undone.
  const returned = (n, s, values, most) => {
    if (!s.writes) return rows(s, values, most);
    c.exec(n.depth === 0 ? "begin immediate" : "savepoint cairn_statement");
    try {
      const out = rows(s, values, most);
      c.exec(n.depth === 0 ? "commit" : "release cairn_statement");
      return out;
    } catch (e) {
      if (c.made.isTransaction) c.exec(n.depth === 0 ? "rollback" : "rollback to cairn_statement; release cairn_statement");
      throw e;
    }
  };
  const ask = async (id, i, text, most, signal) => {
    find(id);
    const s = statement(i);
    if (s.columns.length === 0) throw dbRefused("that statement gives no rows");
    const values = dbValues(text, s.params);
    return inTurn(id, signal, (n) => returned(n, s, values, most), s.table);
  };
  const query = async (id, i, text, signal) => `[${(await ask(id, i, text, Infinity, signal)).join(",")}]`;
  // The first row's JSON, or `undefined` where there is none.
  const first = async (id, i, text, signal) => (await ask(id, i, text, 1, signal))[0];
  const execute = async (id, i, text, signal) => {
    find(id);
    const s = statement(i);
    if (!s.writes) throw dbRefused("that statement changes nothing");
    const values = dbValues(text, s.params);
    return inTurn(id, signal, () => BigInt(apply(s.made.run, s.made, values).changes), s.table);
  };

  // ---- Transactions ----

  // With `Db.Write` the lock is taken at once: a transaction that read first and then wrote
  // could find another had written between, and no wait would mend that.
  const begin = async (id, signal) => {
    const n = await inTurn(id, signal, (parent) => {
      c.exec(parent.depth > 0 ? `savepoint cairn_${parent.depth}` : writes ? "begin immediate" : "begin");
      return (parent.child = node(parent));
    });
    // A task cancelled as this is handed to it never learns its number, and the transaction
    // would keep everything after it waiting. One cancelled before this line has had its
    // signal already, and it won't come again.
    if (signal?.aborted) {
      await rollback(n.id);
      throw dbError("Busy");
    }
    signal?.addEventListener("abort", () => {
      if (!n.used && nodes.has(n.id)) rollback(n.id).catch(() => {});
    });
    return n.id;
  };
  const ending = (id) => {
    const n = find(id);
    if (n.parent === null) throw dbRefused("that `Db` isn't a transaction");
    if (n.child !== null) throw dbRefused("a transaction begun inside that one is still open");
    return n;
  };
  const undo = (n) => {
    if (n.lost || !c.made.isTransaction) return;
    c.exec(n.depth === 1 ? "rollback" : `rollback to cairn_${n.depth - 1}; release cairn_${n.depth - 1}`);
  };
  // Saved, or, if it throws, undone. A reader elsewhere can hold it up, so it is tried for as
  // long as a statement is; nothing else runs on the transaction meanwhile.
  const commit = async (id) => {
    const n = ending(id);
    n.ending = true;
    try {
      if (n.lost || !c.made.isTransaction) throw lose(n);
      const until = dbNow() + wait();
      for (let i = 0; ; i++) {
        try {
          c.exec(n.depth === 1 ? "commit" : `release cairn_${n.depth - 1}`);
          return;
        } catch (e) {
          const why = dbFailure(e);
          if (why.name !== "Busy" || dbNow() >= until) throw why;
        }
        await sleep(DB_AGAIN[i] ?? 50, null);
        if (over) throw dbRefused("the run is over");
      }
    } catch (e) {
      if (!over) undo(n);
      throw e;
    } finally {
      drop(n);
    }
  };
  const rollback = async (id) => {
    const n = ending(id);
    try {
      undo(n);
    } catch (e) {
      throw dbFailure(e);
    } finally {
      drop(n);
    }
  };

  // A program can stop while a transaction it began is open: `work` gave an `Err`, or its
  // task was cancelled between one line and the next, when no call of its hears a signal. So
  // the call that begins one first holds a ticket for as long as it runs. When it ends,
  // however it does, that is told here, and what was begun on the ticket and not saved is
  // undone, with whatever was begun inside it.
  const held = new Map();
  let tickets = 0;
  const ticket = () => ++tickets;
  const hold = (which, signal) =>
    new CorePromise((resolve) => {
      held.set(which, null);
      signal.addEventListener("abort", () => {
        const n = nodes.get(held.get(which));
        held.delete(which);
        abandon(n);
        resolve(0);
      });
    });
  const abandon = (n) => {
    // One being saved is past undoing, and tells by itself how that went.
    if (over || n === undefined || n.ending) return;
    if (n.child !== null) abandon(n.child);
    try {
      undo(n);
    } catch {
      // It says so itself, on the next statement.
    }
    drop(n);
  };
  const beginHeld = async (id, which, signal) => {
    if (held.get(which) !== null) throw dbRefused("a transaction needs a ticket of its own");
    const made = await begin(id, signal);
    // It ended while this waited for its turn.
    if (held.get(which) !== null) {
      abandon(nodes.get(made));
      throw dbError("Busy");
    }
    held.set(which, made);
    return made;
  };

  const close = () => {
    if (over) return;
    over = true;
    nodes.clear();
    // Closing undoes what wasn't committed.
    c?.close();
    for (const wake of [...sleeping]) wake();
  };
  return { __proto__: null, open, query, first, execute, begin, commit, rollback, ticket, hold, beginHeld, close };
};

/**
 * Why a program can't start with the database it is given, or null: there is none, or it isn't
 * the one the program was checked against. `{ why, behind }`: `behind` if migrating is all it
 * needs. Said before anything runs, to whoever can put it right. Any other trouble is the
 * program's to hear of, from `Db.Open`.
 */
const dbUnready = async ({ file, root, section, open, wait = DB_WAIT }) => {
  try {
    const { migrations } = dbSection(section);
    const Database = dbClass(await dbDriver(open));
    const { path } = await dbPlace(file, root, false);
    const c = await dbPatient(wait, () => dbConnect(Database, path, { reads: true, limits: DB_LIMITS, guard: () => false, keys: true }));
    try {
      const pending = await dbPending(await dbPatient(wait, () => dbState(c)), migrations);
      if (pending.length === 0) return null;
      const names = pending.map((m) => `\`${m.name}\``);
      return { why: `the database is without ${names.length === 1 ? `migration ${names[0]}` : `${names.length} migrations, from ${names[0]} on`}`, behind: true };
    } finally {
      c.close();
    }
  } catch (e) {
    const why = dbFailure(e);
    if (why.name === "WrongSchema") return { why: why.message, behind: false };
    return why.message === DB_NONE ? { why: "there is no database yet", behind: true } : null;
  }
};

// Granted by `Db.Read`, the least that opens one: `Db` and `Db.Write` cover it, and a run
// granted only `Db.Read` isn't granted `Db`.
const OWN_DB = {
  __proto__: null,
  needs: "Db.Read",
  exports: (hooks) => {
    const { open, query, first, execute, beginHeld, commit, ticket, hold, close } = makeDb(hooks);
    hooks.atEnd(close);
    return { __proto__: null, open, query, first, execute, begin: beginHeld, commit, ticket, hold };
  },
};
// @end db

// @region db-migrate: `cairn db migrate`'s own. No program carries it.
/**
 * What `migrate` would do, changing nothing: `{ made, applied, pending }`, whether the file is
 * there, how many migrations it has, and those it hasn't, as `[{ number, name }]`. Throws as
 * `migrate` does where the files and the database can't both be right. `open` gives
 * `node:sqlite`.
 */
const plan = async ({ file, root, migrations, open, wait = DB_WAIT }) => {
  const files = await dbFiles(migrations);
  const Database = dbClass(await dbDriver(open));
  const place = await dbPlace(file, root, true);
  const listed = (pending) => pending.map(({ number, name }) => ({ number, name }));
  if (!place.made) return { made: false, applied: 0, pending: listed(files) };
  const state = await dbLook(Database, place.path, wait);
  return { made: true, applied: state.applied.length, pending: listed(await dbPending(state, files)) };
};

// What a database holds, read with nothing written beside it. To read one in WAL mode SQLite
// makes a `-wal` and a `-shm` where there are none, and leaves them. But where there is no
// `-wal`, all there is is in the file itself, and one opened as `immutable` is read alone.
const dbLook = async (Database, path, wait) => {
  const fs = await import("node:fs");
  const { pathToFileURL } = await import("node:url");
  const read = async (place) => {
    const c = await dbPatient(wait, () => dbConnect(Database, place, { reads: true, limits: { attach: 0 }, guard: () => false, keys: true }));
    try {
      return await dbPatient(wait, () => dbState(c));
    } finally {
      c.close();
    }
  };
  // The file's own word for how it is written: 2 is WAL.
  const alone = () => {
    const head = new Uint8Array(20);
    const f = fs.openSync(path, "r");
    try {
      fs.readSync(f, head);
    } finally {
      fs.closeSync(f);
    }
    return head[18] === 2 && !fs.existsSync(`${path}-wal`);
  };
  if (alone()) {
    const itself = pathToFileURL(path);
    itself.search = "immutable=1";
    const [state] = await Promise.allSettled([read(itself)]);
    // Someone who opened it meanwhile may have changed it under this.
    if (alone()) {
      if (state.status === "rejected") throw state.reason;
      return state.value;
    }
  }
  return read(path);
};

/**
 * Applies the migrations a database hasn't had, all or none, and gives
 * `{ applied: [{ number, name }], backup }`: the backup is the name of a copy made beside the
 * file first, or null where there was nothing to copy. `now` gives the time to write down, in
 * milliseconds. What it throws has a `backup` too, if the copy was kept.
 */
const migrate = async ({ file, root, migrations, open, wait = DB_WAIT, now = Date.now }) => {
  const fs = await import("node:fs");
  const { dirname } = await import("node:path");
  const files = await dbFiles(migrations);
  const sqlite = await dbDriver(open);
  const given = { Database: dbClass(sqlite), copy: sqlite?.backup, files, wait, now };
  let folder;
  let within;
  try {
    for (;;) {
      const { path, made } = await dbPlace(file, root, true);
      if (made) return await dbChange(path, given);
      if (files.length === 0) return { applied: [], backup: null };
      if (!fs.existsSync(dirname(path))) {
        folder = dirname(path);
        try {
          within = fs.mkdirSync(folder, { recursive: true });
        } catch {
          throw dbError("Unavailable", "the folder for the database's file can't be made");
        }
        continue;
      }
      const done = await dbMake(path, given);
      if (done !== null) return done;
    }
  } catch (e) {
    // The folders made for it go too, up to the outermost, if nothing is in them.
    try {
      for (let at = folder; within !== undefined; at = dirname(at)) {
        fs.rmdirSync(at);
        if (at === within) break;
      }
    } catch {}
    throw dbFailure(e);
  }
};

// A database made where there is none. It is made beside its place, under another name, and
// gets its own when it is whole: so one that failed, or was stopped, half way was never there.
// The name is given by a link, which takes no file's place, as a rename would. If someone made
// the file meanwhile, theirs stays, and `null` says to look again at what it lacks.
const dbMake = async (path, given) => {
  const fs = await import("node:fs");
  const { randomUUID } = await import("node:crypto");
  const part = `${path}.${randomUUID()}.partial`;
  try {
    fs.closeSync(fs.openSync(part, "wx"));
  } catch {
    throw dbError("Unavailable", "the database's file can't be made: its folder can't be written to");
  }
  try {
    const done = await dbChange(part, given);
    try {
      fs.linkSync(part, path);
    } catch (e) {
      if (e?.code === "EEXIST") return null;
      // A disk with no links (FAT, some on a network): made in its place, which is as safe but
      // for the empty file that one stopped half way leaves.
      return await dbChange(path, given);
    }
    return done;
  } finally {
    for (const left of [part, `${part}-journal`]) fs.rmSync(left, { force: true });
  }
};

// Applies them to the file at `path`. They run in one transaction that takes the lock before
// it looks at what was applied. So two of these at once can't both apply one, the copy is of
// the database as they found it, and a failure in the last undoes the first.
const dbChange = async (path, { Database, copy, files, wait, now }) => {
  const connect = (reads) => dbPatient(wait, () => dbConnect(Database, path, { reads, limits: { attach: 0 }, guard: dbMigrationGuard, keys: false }));
  const c = await connect(false);
  let backup = null;
  let saving = false;
  try {
    await dbPatient(wait, () => c.exec("begin immediate"));
    const state = dbState(c);
    const pending = await dbPending(state, files);
    if (pending.length === 0) return { applied: [], backup: null };
    backup = state.schema.length === 0 && state.applied.length === 0 ? null : await dbCopy(copy, connect, path, now());
    await dbApply(c, pending, () => BigInt(now()));
    saving = true;
    await dbPatient(wait, () => c.exec("commit"));
    return { applied: pending.map(({ number, name }) => ({ number, name })), backup };
  } catch (e) {
    const why = dbFailure(e);
    // Nothing was changed, so the copy is of nothing that is gone, and each try would leave
    // another. Kept if it was the saving that failed.
    if (backup !== null && !saving) (await import("node:fs")).rmSync(`${path}${backup.slice(backup.lastIndexOf(".backup-"))}`, { force: true });
    else if (backup !== null) why.backup = backup;
    throw why;
  } finally {
    // Undoes whatever wasn't committed.
    c.close();
  }
};

// A copy of the whole database, its WAL included, read through a second connection while the
// first holds the lock, so that it can't change. The empty file is made first, with the
// original's permissions, and only if there is none of that name. It gets a backup's name when
// it is whole: one stopped half way can't be opened, and looked like any other.
const dbCopy = async (backup, connect, path, at) => {
  const fs = await import("node:fs");
  const { basename } = await import("node:path");
  const stamp = new Date(at).toISOString().replace(/[-:]/g, "").replace(".", "-");
  const to = `${path}.backup-${stamp}`;
  const part = `${to}.partial`;
  const failed = () => dbError("Unavailable", "the database couldn't be copied first, so nothing was applied");
  if (typeof backup !== "function") throw failed();
  let from;
  let made = false;
  try {
    if (fs.existsSync(to)) throw failed();
    fs.closeSync(fs.openSync(part, "wx", fs.statSync(path).mode & 0o777));
    made = true;
    from = await connect(true);
    await backup(from.made, part);
    fs.renameSync(part, to);
  } catch {
    if (made) fs.rmSync(part, { force: true });
    throw failed();
  } finally {
    from?.close();
  }
  return basename(to);
};
// @end db-migrate

export { OWN_DB, makeDb, dbUnready, migrate, plan };
