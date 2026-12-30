// One connection to a program's database (decisions 0113 and 0123): it opens the file, holds
// each of the program's statements against what the run may do, and runs them by number, one
// at a time. `db-sqlite.mjs`, before this, is what it is made of.
//
// It runs in a process of its own, so that a statement can be stopped: nothing can interrupt
// one in the process it runs in. So these two files go into the loader as one text,
// `DB_ENGINE`, which `db.mjs` gives to a process it starts, or, for a test and on a host that
// isn't Node, reads as a module of its own. Nothing in them can use a name of the loader's.
//
// The module isn't trusted. Its `cairn.db` section holds a numbered list of statements, and it
// calls them by number, so nothing it says is SQL. But the section came with the module, so it
// may lie: what a statement does is what SQLite says it does, when it is prepared under an
// authorizer that allows only what the run was granted. All are prepared before the program is
// handed anything.
import { apply, isInteger, DB_ROWS, DB_BYTES, DB_WAIT, DB_LIMITS, DB_FUNCTIONS, DB_DOES, dbError, dbRefused, dbSays, dbFailure, dbValues, dbWrite, dbBytes, dbSection, DB_NONE, dbPlace, dbPatient, dbConnect, dbState, dbPending, dbClass, dbDriver, dbInMemory } from "./db-sqlite.mjs";

const DB_MODULE = "node:sqlite";

/**
 * Opens the database and prepares the program's statements. `given`:
 *   file, root   the database's file, and the project's folder it must be in
 *   section      the module's `cairn.db`, parsed
 *   reads        whether the run may only read
 *   wait         how long to wait for a lock while opening, in milliseconds
 *   memory       for a test: the project's migrations, instead of `file`
 *   driver       gives `node:sqlite`, for a test of the host
 * Gives `{ ask, open, close }`. `watch`, if there is one, is told as a statement begins and
 * ends, and says whether what one wrote is still wanted. What fails is an `Error` of
 * `dbError`'s; one because the database is behind has `behind`, the names of the migrations it
 * is without.
 */
const dbEngine = async ({ file, root, section: said, reads, wait = DB_WAIT, memory, driver = () => import(DB_MODULE) }, watch = { begin() {}, end() {} }) => {
  let c = null;
  let version = 0n;
  // What the authorizer saw while a statement was prepared: whether it is one that reads or
  // writes rows at all, and which table it writes.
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
        if (reads || base !== "main" || !tables.has(a)) return false;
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
      throw why.name === "Failed" ? refused(`can't be prepared: ${dbSays(e)}`) : why.name === "TooManyBytes" ? refused("is too long") : why;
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
    s.held = / limit[ (]+case when \(/.test(s.sql);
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

  const section = dbSection(said);
  const Database = dbClass(await dbDriver(driver));
  const options = { reads, limits: DB_LIMITS, guard, keys: true };
  // @region db-memory: left out with the db-test region.
  if (memory) c = await dbInMemory(Database, memory, options);
  // @end db-memory
  if (c === null) {
    const place = await dbPlace(file, root, false);
    c = await dbPatient(wait, () => dbConnect(Database, place.path, options));
    // What a statement sorts, or keeps beside it, stays in memory, where the watch sees it. In
    // a file beside the system's others, one statement wrote 4.7 GB in 8 seconds.
    c.exec("pragma temp_store = 2");
    // What is being saved goes beside the database first. After a statement that wrote a great
    // deal, and was stopped, that file gives its room back.
    c.exec("pragma journal_size_limit = 16777216");
  }
  try {
    const state = await dbPatient(wait, () => dbState(c));
    const pending = await dbPending(state, section.migrations);
    if (pending.length > 0) {
      const why = dbError("WrongSchema", `the database is without migration ${pending[0].number}: \`cairn db migrate --apply\` applies it`);
      why.behind = pending.map((m) => m.name);
      throw why;
    }
    // The migrations' own, and no other's. A virtual table runs code of its own.
    tables = new Set(state.made.filter((r) => r[0] === "table" && !/^\s*create\s+virtual\b/i.test(r[3])).map((r) => r[1]));
    await dbPatient(wait, () => {
      version = c.ask("pragma schema_version")[0][0];
      section.statements.forEach(prepare);
    });
  } catch (e) {
    c.close();
    throw dbFailure(e);
  } finally {
    seen = null;
  }

  // ---- Statements ----

  const statement = (i) => {
    const { statements } = section;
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
        if (out.length === DB_ROWS) throw dbError("TooManyRows", `${DB_ROWS}`);
        let text = "";
        for (let i = 0; i < s.columns.length; i++) {
          const piece = s.columns[i].before + dbWrite(s.columns[i], value[i]);
          bytes += dbBytes(piece);
          if (bytes > DB_BYTES) throw dbError("TooManyBytes", `${DB_BYTES}`);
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
  // One statement, watched for as long as it runs. One that writes is saved, or not, by
  // itself: SQLite would save it as it ends, but the watch must not stop the saving, whose
  // outcome nobody would know then. And one that writes and gives rows has written all of
  // them by the first it gives: if the answer is then too large, or a row isn't what it
  // should be, the writing is undone.
  const run = async (s, text, f) => {
    const values = dbValues(text, s.params);
    const watched = () => {
      watch.begin();
      try {
        return f(values);
      } finally {
        watch.end();
      }
    };
    if (!s.writes) return watched();
    const alone = !c.made.isTransaction;
    // A failure undoes what a statement wrote, so inside a transaction only one that gives rows
    // needs a place to go back to.
    if (!alone && s.columns.length === 0) return watched();
    c.exec(alone ? "begin immediate" : "savepoint cairn_statement");
    try {
      const out = watched();
      // Whoever asked may have given up meanwhile. The last moment to look: a saving that has
      // begun is finished, whatever is said while it is.
      if (alone && watch.wanted !== undefined && !(await watch.wanted())) throw dbError("Busy");
      c.exec(alone ? "commit" : "release cairn_statement");
      return out;
    } catch (e) {
      if (c.made.isTransaction) c.exec(alone ? "rollback" : "rollback to cairn_statement; release cairn_statement");
      throw e;
    }
  };
  const asked = (i, text, most) => {
    const s = statement(i);
    if (s.columns.length === 0) throw dbRefused("that statement gives no rows");
    return run(s, text, (values) => rows(s, values, most));
  };

  // What may be asked of it. `depth` is how many transactions are open, with that one.
  const does = {
    __proto__: null,
    // How many rows, and then the rows: `2[{...},{...}]`.
    query: async (i, text) => {
      const all = await asked(i, text, Infinity);
      return `${all.length}[${all.join(",")}]`;
    },
    // The first row's JSON, or `undefined` where there is none.
    first: async (i, text) => (await asked(i, text, 1))[0],
    execute: (i, text) => {
      const s = statement(i);
      if (!s.writes) throw dbRefused("that statement changes nothing");
      return run(s, text, (values) => BigInt(apply(s.made.run, s.made, values).changes));
    },
    // With `Db` the lock is taken at once: a transaction that read first and then wrote
    // could find another had written between, and no wait would mend that.
    begin: (depth) => c.exec(depth > 1 ? `savepoint cairn_${depth - 1}` : reads ? "begin" : "begin immediate"),
    commit: (depth) => c.exec(depth === 1 ? "commit" : `release cairn_${depth - 1}`),
    rollback: (depth) => {
      if (c.made.isTransaction) c.exec(depth === 1 ? "rollback" : `rollback to cairn_${depth - 1}; release cairn_${depth - 1}`);
    },
  };
  const explain = (e, s) => {
    const why = dbFailure(e, s?.table, s?.held);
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
  return {
    ask: async (what, i, text) => {
      try {
        return await does[what](i, text);
      } catch (e) {
        throw explain(e, text === undefined ? undefined : section.statements[i]);
      }
    },
    // Whether a transaction is open: some failures end the whole of one.
    open: () => c.made.isTransaction,
    // What isn't saved is undone. What is goes into the one file first: SQLite does that for the
    // last to close it, and not if that is a program that may only read it.
    close: () => {
      try {
        if (c.made.isTransaction) c.exec("rollback");
        c.exec("pragma wal_checkpoint(truncate)");
      } catch {}
      c.close();
    },
  };
};

// ---- The process ----

// Beside the thread that asks SQLite, which can't be interrupted, one that watches it. It ends
// the process when a statement takes too long or too much memory, or when the program it
// works for is gone, and says which first. While nothing runs it sleeps, and costs nothing.
// It reads `bell`: how often a statement began or ended, odd while one runs; and whether it
// must be woken. Whichever of the two adds the one that ends a statement decides how it ended,
// so none is stopped once it is over, when it may be being saved. Its own text is run, so it can
// use nothing from outside.
const dbWatcher = () => {
  const { workerData, parentPort } = require("node:worker_threads");
  const { bell, limit, room, parent } = workerData;
  const { writeSync } = require("node:fs");
  const stop = (why) => {
    // It was over just now, by itself.
    if (Atomics.compareExchange(bell, 0, last, last + 1) !== last) return;
    try {
      writeSync(1, why);
    } catch {}
    process.kill(process.pid, "SIGKILL");
    Atomics.wait(bell, 2, 0);
  };
  // Windows keeps the number of a parent that is gone.
  const gone = () => {
    if (process.ppid !== parent) return true;
    try {
      return !process.kill(parent, 0);
    } catch (e) {
      return e.code === "ESRCH";
    }
  };
  let last = 0;
  let since = 0;
  let before = 0;
  let quiet = 0;
  parentPort.postMessage(0);
  for (;;) {
    const now = Atomics.load(bell, 0);
    if (now !== last) {
      last = now;
      since = performance.now();
      before = process.memoryUsage.rss();
      quiet = 0;
    } else if (now % 2 !== 0) {
      if (performance.now() - since > limit) stop("time");
      if (process.memoryUsage.rss() - before > room) stop("memory");
      if (gone()) stop("alone");
    } else if (++quiet > 20) {
      quiet = 0;
      Atomics.store(bell, 1, 1);
      // One may have begun since it was looked at, when nobody was asleep to wake.
      if (Atomics.load(bell, 0) === last) Atomics.wait(bell, 1, 1);
      Atomics.store(bell, 1, 0);
      continue;
    }
    Atomics.wait(bell, 2, 0, 20);
  }
};

/**
 * What the process does. Its first message is `dbEngine`'s `given`, with how long a statement
 * may run, `limit`, in milliseconds, and how far the process may grow meanwhile, `room`, in
 * bytes. It answers with nothing, or with what failed. Each after that is `[what, i, text]`,
 * and its answer `[open, value]`, or `[open, null, failure]`; or `"unwanted"`, which has no
 * answer: nobody will hear how what it was asked last went.
 */
const dbServe = () => {
  // A terminal's Ctrl-C reaches every process it started, and a service's manager stops all of
  // them. The program decides when it is over, and this one ends with it.
  for (const name of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(name, () => {});
  let engine = null;
  let unwanted = false;
  const failed = (e) => {
    const { name, message, behind } = dbFailure(e);
    return { name, message, behind };
  };
  const send = (answer) => {
    if (process.connected) process.send(answer, () => {});
  };
  process.on("disconnect", () => {
    engine?.close();
    process.exit(0);
  });
  process.once("message", async ({ limit, room, ...given }) => {
    try {
      const { Worker } = await import("node:worker_threads");
      const bell = new Int32Array(new SharedArrayBuffer(12));
      const watcher = new Worker(`(${dbWatcher})()`, { eval: true, env: {}, execArgv: [], workerData: { bell, limit, room, parent: process.ppid } });
      watcher.on("error", () => process.exit(1));
      watcher.unref();
      let rung = 0;
      const begin = () => {
        rung = (Atomics.add(bell, 0, 1) + 1) | 0;
        if (Atomics.load(bell, 1) === 1) {
          Atomics.store(bell, 1, 0);
          Atomics.notify(bell, 1);
        }
      };
      // If the watch has said that it is stopped, it goes no further.
      const end = () => {
        if (Atomics.compareExchange(bell, 0, rung, rung + 1) !== rung) Atomics.wait(bell, 2, 0);
      };
      // Twice round the loop, and what the program had said by now has been read.
      const wanted = async () => {
        for (let i = 0; i < 2; i++) await new Promise(setImmediate);
        return !unwanted;
      };
      // Nothing is run that isn't watched.
      await new Promise((resolve) => watcher.once("message", resolve));
      engine = await dbEngine(given, { begin, end, wanted });
    } catch (e) {
      return send([false, null, failed(e)]);
    }
    process.on("message", async (message) => {
      if (message === "unwanted") return void (unwanted = true);
      unwanted = false;
      const [what, i, text] = message;
      let answer;
      try {
        const value = await engine.ask(what, i, text);
        answer = [engine.open(), value];
      } catch (e) {
        answer = [engine.open(), null, failed(e)];
      }
      send(answer);
    });
    send([false]);
  });
};

export { dbEngine, dbServe, DB_NONE };
