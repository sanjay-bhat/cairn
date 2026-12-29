// The program's half of `Std.Db` (decisions 0113 and 0123): who may ask the database, and when.
// What is asked, `db-engine.mjs` runs, in a process this starts: a statement that takes too
// long, or too much memory, or whose task is cancelled, ends that process and nothing else.
//
// The loader joins this file to itself. What it needs of the host is `hooks`:
//   hooks.granted(capability)   whether the run was granted it
//   hooks.panic(text)           ends the program
//   hooks.atEnd(f)              calls `f` when the run is over, however it ends
//   hooks.db                    undefined for a project with no database, or
//     { file, root,             the database's file, and the project's folder it must be in
//       section,                the module's `cairn.db`, parsed
//       of,                     an object that is the same for every run of one program: those
//                               share their processes
//       seconds,                how long one statement may run (10)
//       room,                   how far a process may grow over one statement, in bytes
//       memory,                 for a test: the project's migrations, `[{ number, name, text }]`,
//                               instead of `file`. The same array for each test is quicker.
//       driver,                 for a test of the host: gives `node:sqlite`, or what stands in
//       wait }                  how long a statement waits for its turn, in milliseconds (5,000)
//
// Every failure is an `Error` whose `name` is the case of `DbError` and whose `message` is
// what the case carries. No message holds a value, a path or a statement's text.
//
// `db-sqlite.mjs` and `db-engine.mjs` go before this one, as one text, `DB_ENGINE`. Joined to
// the loader this loses its `import` and `export` lines and the `db-alone` region, whose names
// the loader has.
import { dbNow, dbTimer, dbUntimer, DB_WAIT, DB_LIMITS, dbError, dbFailure, dbPlace, dbPatient, dbConnect, dbState, dbPending, dbApply, dbMigrationGuard, dbFiles, dbClass, dbDriver } from "./db-sqlite.mjs";

// @region db-alone: what the loader has already, under the same name.
import { readFileSync } from "node:fs";
const getRandom = globalThis.crypto?.getRandomValues?.bind(globalThis.crypto);
const CorePromise = Promise;
const DB_ENGINE = ["db-sqlite.mjs", "db-engine.mjs"].map((name) => readFileSync(new URL(name, import.meta.url), "utf8").replace(/^(import|export) .*$/gm, "")).join("\n");
// @end db-alone

// @region db: left out of a module that binds none of `cairn:db`.
const dbLater = globalThis.setTimeout;
const dbNever = globalThis.clearTimeout;
const dbClock = performance.now.bind(performance);
// How long a statement waits for its turn, and how long to leave a lock someone else holds
// before asking again, in milliseconds.
const DB_TURN = 5_000;
const DB_RETRY = [1, 2, 5, 10, 20];
// How long one statement may run, in seconds, where the project doesn't say.
const DB_SECONDS = 10;
const dbSeconds = (n) => Number.isInteger(n) && n >= 1 && n <= 3600;
// How far a process may grow over one statement, in bytes. The largest answer there may be
// takes 225 MB to read, sort and write; a runaway one would sort for ever.
const DB_ROOM = 512_000_000;
// How many processes a program's runs share. Each is some 50 MB, and SQLite lets one write.
const DB_PROCESSES = 4;
// How long those that wait leave it before another process is started: most statements are over
// sooner than one starts.
const DB_CROWD = 25;
// How long a statement whose task was cancelled has to end by itself: most do, and stopping
// one costs a process.
const DB_GRACE = 50;
// How long the processes are kept when no run has the database open.
const DB_LINGER = 1_000;
// How long a process may take to start, over how long it may wait for a lock.
const DB_START = 30_000;

const dbFail = (name, message = "") => {
  const e = new Error(message);
  e.name = name;
  return e;
};
const dbGone = () => dbFail("Refused", "that `Db` isn't open: a transaction's ends with it");
const dbOver = () => dbFail("Refused", "the run is over");

// Those that wait for something, and are given it in the order they came.
const dbQueue = () => {
  const waiting = new Set();
  return {
    waiting,
    // What `pass` hands over, or `undefined` when `ms` have passed, or the signal has come.
    // While it waits it is in `among` too, if that is given.
    wait: (ms, signal, among) =>
      new CorePromise((resolve) => {
        const end = (got) => {
          dbNever(timer);
          waiting.delete(end);
          among?.delete(end);
          signal?.removeEventListener("abort", stop);
          resolve(got);
        };
        const stop = () => end(undefined);
        const timer = ms === Infinity ? undefined : dbLater(stop, Math.max(ms, 0));
        waiting.add(end);
        among?.add(end);
        signal?.addEventListener("abort", stop);
      }),
    // Hands it to the one that has waited longest, and says whether there was one.
    pass: (got) => {
      for (const end of waiting) {
        end(got);
        return true;
      }
      return false;
    },
    // Tells them all that there will be nothing.
    end: (got) => {
      for (const end of [...waiting]) end(got);
    },
  };
};

// ---- One connection ----
//
// A line to a `dbEngine`, wherever it runs: `ask(message, signal)`, one at a time; `asked()`,
// whether it is being; `open`, whether a transaction was, at the last answer; `lives()`, whether
// it can be asked again; `ended`, a promise of when it was over; `broken`, if it was stopped as
// it worked; `stop()`, which ends what it is asked now; and `end()`.

// The engine as a module of this process, where nothing can stop a statement: for a test, whose
// database is gone with it, and on a host that isn't Node.
let dbModule;
const dbHere = async (given) => {
  let dbEngine;
  try {
    ({ dbEngine } = await (dbModule ??= import(/* @vite-ignore */ `data:text/javascript,${encodeURIComponent(`${DB_ENGINE}\nexport { dbEngine };`)}`)));
  } catch {
    throw dbFail("Unavailable", "this host has no database");
  }
  const engine = await dbEngine(given);
  let told;
  let over = false;
  const line = {
    open: false,
    lives: () => !over,
    ended: new CorePromise((resolve) => (told = resolve)),
    ask: async ([what, i, text]) => {
      if (over) throw dbOver();
      try {
        return await engine.ask(what, i, text);
      } finally {
        line.open = engine.open();
      }
    },
    asked: () => false,
    stop() {},
    end: () => {
      if (over) return;
      over = true;
      // Closing undoes what wasn't saved.
      engine.close();
      told();
    },
  };
  return line;
};

// The engine in a process of its own. It is given an empty environment, so nothing the program
// was started with is in it, and its text on its standard input, so there is no file to find.
// Those that run. When the program has nothing left to do, each is told to close the database,
// and the program stays until it has: only then is all that was saved in the one file, and
// not some of it beside it, where someone who copies the file next would miss it.
const dbRunning = new Set();
// They end one after another: of two that close a database at the same moment, each finds the
// other there, and neither puts away what is beside the file.
let dbEnding = CorePromise.resolve();
const dbLast = () => {
  for (const line of dbRunning) {
    line.last = true;
    line.end();
  }
};
const dbThere = async (given) => {
  const { spawn } = await import("node:child_process");
  const { file, root, section, reads, wait, room } = given;
  const limit = given.seconds * 1000;
  const started = () => dbFail("Unavailable", "the process that asks the database didn't start");
  let child;
  try {
    child = spawn(process.execPath, ["--no-warnings", "--max-semi-space-size=8", "--input-type=module", "-"], {
      // Electron's own program is Node only when told so, and Windows starts nothing without
      // its root.
      env: { ELECTRON_RUN_AS_NODE: "1", ...(process.platform === "win32" ? { SystemRoot: process.env.SystemRoot } : {}) },
      stdio: ["pipe", "pipe", "ignore", "ipc"],
      serialization: "advanced",
      windowsHide: true,
    });
  } catch (e) {
    throw e?.code === "ERR_ACCESS_DENIED" ? dbFail("Unavailable", "Node was started with `--permission`, and asking the database takes a process of its own, with a thread that watches it: add `--allow-child-process --allow-worker`") : started();
  }
  // With no file left to open there is nothing to speak to it through, and it says so later.
  if (child.stdin === undefined) {
    child.on("error", () => {});
    throw started();
  }
  let told;
  let waits = null;
  let why = "";
  let over = false;
  let killed = false;
  let cancelled = false;
  // One that was killed may still answer, if it had just done what it was asked. It is asked
  // nothing more.
  const lives = () => !over && !killed && child.connected;
  const line = { open: false, broken: false, lives, asked: () => waits !== null, ended: new CorePromise((resolve) => (told = resolve)) };
  // The program stays for as long as it waits for an answer, or to hear that there will be none,
  // and no longer.
  const holds = (on) => {
    const how = on ? "ref" : "unref";
    child[how]();
    child.channel?.[how]();
    child.stdout[how]?.();
  };
  const settle = (f) => {
    const was = waits;
    waits = null;
    holds(false);
    if (was !== null) f(was);
  };
  const gone = new CorePromise((resolve) => child.on("exit", resolve));
  // What the system can't end, stuck on a drive that went away, holds up nobody for ever.
  const leaves = () =>
    new CorePromise((resolve) => {
      gone.then(resolve);
      dbLater(() => {
        closed();
        holds(false);
        resolve();
      }, DB_TURN)?.unref?.();
    });
  const kill = () => {
    killed = true;
    child.kill("SIGKILL");
    const left = leaves();
    dbEnding = dbEnding.then(() => left);
  };
  const failure = () => {
    if (why.startsWith("time")) return dbFail("TimedOut", `${limit}`);
    if (why.startsWith("memory")) return dbFail("TooLarge", `${room}`);
    if (cancelled) return dbFail("Busy");
    return dbFail("Failed", "the process that asks the database ended before it answered");
  };
  const closed = () => {
    if (over) return;
    over = true;
    line.open = false;
    line.broken = killed || waits !== null;
    settle(({ reject }) => reject(failure()));
    told();
  };
  child.stdout.on("data", (text) => (why += text));
  // `close` comes once all it said is read, but not at all where this end closed the channel:
  // then `exit` is the last there is, and `line.end` has said already that the line is over.
  child.on("close", closed);
  gone.then(() => dbRunning.delete(line));
  // It never began, or a message couldn't go: `close` follows, but for one that never began.
  child.on("error", () => {
    if (child.pid !== undefined) return;
    dbRunning.delete(line);
    closed();
  });
  child.on("message", ([open, value, failed]) => {
    line.open = open && !killed;
    settle(({ resolve, reject }) => {
      if (failed === undefined) return resolve(value);
      const e = dbFail(failed.name, failed.message);
      if (failed.behind) e.behind = failed.behind;
      reject(e);
    });
  });
  const send = (message) =>
    new CorePromise((resolve, reject) => {
      if (over || !child.connected) return reject(failure());
      // An answer says nothing of what it is to, so two at once could get each other's. Whoever
      // asks waits for a turn. If that ever goes wrong, nothing of either is kept.
      if (waits !== null) {
        kill();
        return reject(dbFail("Failed", "the database was asked two things at once, and did neither"));
      }
      waits = { resolve, reject };
      holds(true);
      child.send(message, () => {});
    });
  let grace;
  line.stop = () => {
    if (waits === null) return;
    // It looks for this before it saves what a statement by itself wrote.
    if (child.connected) child.send("unwanted", () => {});
    grace ??= dbLater(() => {
      cancelled = true;
      kill();
    }, DB_GRACE);
  };
  line.ask = async (message, signal) => {
    // A signal that has come won't come again.
    if (signal?.aborted) throw dbFail("Busy");
    signal?.addEventListener("abort", line.stop);
    try {
      return await send(message);
    } finally {
      signal?.removeEventListener("abort", line.stop);
      dbNever(grace);
      grace = undefined;
    }
  };
  // Closed as it should be, if nothing runs: what wasn't saved is undone either way. It can't be
  // asked from here on, though it is there for a moment more, and the program stays for that.
  line.end = () => {
    if (over) return;
    if (waits !== null) return kill();
    closed();
    holds(true);
    dbEnding = dbEnding.then(() => {
      if (child.connected) child.disconnect();
      const late = new CorePromise((resolve) =>
        dbLater(() => {
          child.kill("SIGKILL");
          leaves().then(resolve);
        }, DB_TURN)?.unref?.(),
      );
      return new CorePromise((resolve) => (gone.then(resolve), late.then(resolve)));
    });
  };
  if (!process.listeners("beforeExit").includes(dbLast)) process.on("beforeExit", dbLast);
  dbRunning.add(line);
  const slow = dbLater(kill, DB_START + wait);
  try {
    child.stdin.on("error", () => {});
    child.stdin.unref?.();
    child.stdin.end(`${DB_ENGINE}\ndbServe();`);
    await send({ file, root, section, reads, wait, limit, room });
  } catch (e) {
    const died = over;
    line.end();
    throw died ? started() : e;
  } finally {
    dbNever(slow);
  }
  return line;
};

// Deno and Bun have a `process` too, and start no process that can be spoken to in this way.
const dbOnNode = () => typeof process === "object" && typeof process?.versions?.node === "string" && globalThis.Deno === undefined && globalThis.Bun === undefined;

// ---- The connections a program's runs share ----

/**
 * At most `most` lines, made by `start`. One that asks has a line to itself until it gives it
 * back, so ending one ends nothing of anyone else's.
 */
const dbPool = (start, most, linger) => {
  const free = [];
  const queue = dbQueue();
  // Those who only want to know that there is one.
  const openers = dbQueue();
  const lines = new Set();
  let starting = 0;
  let timer;
  let users = 0;
  const grow = async () => {
    starting++;
    let line;
    try {
      line = await start();
    } catch (e) {
      // Whoever waits is told, but for those a line is on its way back to.
      if (lines.size === 0) for (const all of [openers, queue]) all.end({ failed: e });
      return;
    } finally {
      starting--;
    }
    lines.add(line);
    line.ended.then(() => {
      lines.delete(line);
      const at = free.indexOf(line);
      if (at >= 0) free.splice(at, 1);
      // Another at once in place of the last, so the next statement needn't wait for it, and in
      // place of one that was stopped: what that had begun to write is put right as the
      // database is opened, and until then a program that may only read it can't. Where the
      // system ends each as it starts, there is no other until somebody asks for one.
      if (users > 0 && line.used && (lines.size === 0 || line.broken) && starting === 0 && !line.last) grow();
      else crowd();
    });
    openers.end(true);
    give(line);
    crowd();
  };
  // Starts another line for those that wait, if they have waited a while or there is none.
  const crowd = () => {
    if (queue.waiting.size === 0 || starting > 0 || lines.size >= most) return;
    if (lines.size === 0) return void grow();
    timer ??= dbLater(() => {
      timer = undefined;
      if (queue.waiting.size > 0 && starting === 0 && lines.size < most) grow();
    }, DB_CROWD);
  };
  // A line, or `undefined` when the wait is over. One that can't be made is what this throws.
  const take = async (ms, signal, among) => {
    while (free.length > 0) {
      const line = free.pop();
      if (line.lives()) return uses(line);
    }
    const waits = queue.wait(ms, signal, among);
    crowd();
    return uses(heard(await waits));
  };
  const uses = (line) => {
    if (line !== undefined) line.used = true;
    return line;
  };
  const heard = (got) => {
    if (got?.failed !== undefined) throw got.failed;
    return got;
  };
  // Until there is a line, whoever has it: the database could be opened, and is the one the
  // program was checked against. It waits for none to be free, so four that are busy hold up
  // no one who only opens it.
  const ready = async (among) => {
    if (lines.size > 0) return;
    const waits = openers.wait(Infinity, undefined, among);
    if (starting === 0) grow();
    heard(await waits);
  };
  const give = (line) => {
    if (!line.lives()) return;
    // Nobody is handed another's transaction. Undoing it costs less than another process.
    if (line.open) {
      line.ask(["rollback", 1]).then(
        () => (line.open ? line.end() : give(line)),
        () => line.end(),
      );
      return;
    }
    if (!queue.pass(line)) free.push(line);
    if (users === 0) empty();
  };
  // Nobody has the database open: the lines are kept a while for whoever opens it next.
  const empty = () => {
    const end = () => {
      if (users > 0) return;
      // One that is undoing what was open comes back to `give`.
      for (const line of [...lines]) if (!line.asked()) line.end();
    };
    if (linger === 0) end();
    else dbLater(end, linger)?.unref?.();
  };
  const leave = () => {
    if (--users === 0) empty();
  };
  return { take, give, ready, leave, join: () => users++ };
};
// By program, and by what its runs ask with.
const dbPools = new WeakMap();
const dbPoolOf = (given, reads) => {
  const { file, root, section, memory, driver, of, seconds = DB_SECONDS, room = DB_ROOM, wait = DB_TURN } = given;
  const start = () => (memory || driver !== undefined || !dbOnNode() ? dbHere : dbThere)({ file, root, section, reads, wait, memory, driver, seconds, room });
  if (of === undefined || memory) return dbPool(start, memory ? 1 : DB_PROCESSES, 0);
  if (!dbPools.has(of)) dbPools.set(of, new Map());
  const pools = dbPools.get(of);
  const key = JSON.stringify([file, root, reads, seconds]);
  if (!pools.has(key)) pools.set(key, dbPool(start, DB_PROCESSES, DB_LINGER));
  return pools.get(key);
};

// ---- A program's database ----

/** `cairn:db` for one instance of a program, and `close`, for when its run is over. */
const makeDb = (hooks) => {
  const { seconds } = hooks.db ?? {};
  let pool = null;
  let joined = false;
  let over = false;
  let opening = null;
  const wait = hooks.db?.wait ?? DB_TURN;

  // Each `Db` the program holds, by its number: the database, or a transaction, whose `parent`
  // is the one it was begun on, and which has a line of its own from its first to its last. The
  // numbers are random, so one from another instance, or a guess, is none of these.
  //
  // One thing is done on a `Db` at a time, in the order they were asked: `busy` while one is, or
  // while a transaction begun on it is open.
  const nodes = new Map();
  const node = (parent, line) => {
    const pick = new Uint32Array(1);
    do getRandom(pick);
    while ((pick[0] >>>= 1) === 0 || nodes.has(pick[0]));
    const n = { id: pick[0], parent, line, depth: parent === null ? 0 : parent.depth + 1, child: null, busy: false, queue: dbQueue(), used: false, ending: false, unwanted: false, lost: false, told: undefined };
    nodes.set(n.id, n);
    return n;
  };
  const find = (id) => {
    const n = nodes.get(id);
    if (over || n === undefined || n.ending) throw dbGone();
    n.used = true;
    return n;
  };
  // The turn is the next one's, if anyone waits.
  const pass = (n) => {
    if (!n.queue.pass(true)) n.busy = false;
  };
  const drop = (n) => {
    if (!nodes.delete(n.id)) return;
    n.ending = true;
    n.told?.("undone");
    // Whoever waited for a transaction inside this one is told that this one is over too.
    n.queue.end();
    if (n.parent === null) return;
    n.parent.child = null;
    if (n.parent.line === null) pool.give(n.line);
    pass(n.parent);
  };

  // Everything that waits now, so that the end of the run leaves no timer behind.
  const waits = new Set();
  const locks = dbQueue();
  // The lines asked something now by a statement of no transaction.
  const asking = new Set();

  // Runs `job` on a `Db` when it is that one's turn, with the line to ask. While another process
  // holds the lock, it is asked for again: the line is somebody else's meanwhile, and the turn
  // isn't, or what was asked after this would be done before it.
  const inTurn = async (id, signal, job) => {
    const until = dbClock() + wait;
    const n = find(id);
    if (signal?.aborted) throw dbFail("Busy");
    if (n.busy) {
      const mine = await n.queue.wait(until - dbClock(), signal, waits);
      if (mine === undefined) {
        find(id);
        throw dbFail("Busy");
      }
    } else n.busy = true;
    // The turn is this one's from here until `pass`, or until the end of what it began.
    try {
      for (let tries = 0; ; tries++) {
        let line = null;
        try {
          find(id);
          if (signal?.aborted) throw dbFail("Busy");
          if (n.lost || (n.depth > 0 && !n.line.open)) throw lose(n);
          line = n.line ?? (await pool.take(until - dbClock(), signal, waits));
          if (line === undefined) throw dbFail("Busy");
          if (over) throw dbOver();
          if (n.line === null) asking.add(line);
          return await job(n, line);
        } catch (why) {
          // Some failures end the whole transaction (a full disk, `insert or rollback`, a process
          // that was stopped). What came next would then be saved by itself, with nothing to undo
          // it.
          if (n.depth > 0 && !n.line.open) lose(n);
          if (why.name !== "Busy" || signal?.aborted || dbClock() >= until) throw why;
        } finally {
          if (line) asking.delete(line);
          if (line && n.line === null && n.child === null) pool.give(line);
        }
        await locks.wait(Math.min(DB_RETRY[tries] ?? 50, until - dbClock()), signal, waits);
      }
    } finally {
      if (n.child === null) pass(n);
    }
  };
  const lose = (n) => {
    for (let at = n; at.parent !== null; at = at.parent) at.lost = true;
    return dbFail("Failed", "the database ended this transaction by itself, and nothing in it was saved");
  };

  // ---- Opening ----

  const connect = async () => {
    const given = hooks.db;
    if (given === undefined || given === null) throw dbFail("Unavailable", "this program's host gives it no database");
    if (seconds !== undefined && !dbSeconds(seconds) && given.of !== undefined) throw dbFail("Unavailable", "a statement's `seconds` are a whole number, from 1 to 3600");
    pool ??= dbPoolOf(given, !hooks.granted("Db.Write"));
    joined = true;
    pool.join();
    try {
      await pool.ready(waits);
      if (over) throw dbOver();
    } catch (e) {
      leave();
      throw e;
    }
    return node(null, null).id;
  };
  const leave = () => {
    if (!joined) return;
    joined = false;
    pool.leave();
  };
  const open = async () => {
    if (!hooks.granted("Db.Read")) hooks.panic("opening the database needs `Db.Read`, which this program's host doesn't grant");
    if (over) throw dbOver();
    // Asked again, it is the same `Db`.
    try {
      return await (opening ??= connect());
    } catch (e) {
      opening = null;
      throw e;
    }
  };

  // ---- Statements ----

  // Each is told to the run's trace (decision 0133): what it does, to which tables, and how
  // many rows it gave or changed. It is done for the transaction it is in.
  const asCall = hooks.call ?? ((_, __, job) => job());
  const asks = (how, rows, gives = (got) => got) => (id, i, text, signal) => {
    const s = hooks.db?.section?.statements?.[i];
    const said = { __proto__: null, db: s?.kind, table: s?.tables?.join(",") };
    const job = async () => {
      const got = await inTurn(id, signal, (_, line) => line.ask([how, i, text], signal));
      // @region db-seen: left out with the db-test region.
      hooks.asks?.saw?.(s?.sql, text, typeof got === "string" ? got.slice(got.indexOf("[")) : "");
      // @end db-seen
      said.rows = rows(got);
      return gives(got);
    };
    return asCall(said, signal, job, nodes.get(id)?.told?.n);
  };
  // The engine says how many there are before the rows themselves.
  const query = asks("query", (got) => parseInt(got, 10), (got) => got.slice(got.indexOf("[")));
  const first = asks("first", (got) => (got === undefined ? 0 : 1));
  const execute = asks("execute", Number);

  // ---- Transactions ----

  const begin = async (id, signal) => {
    const n = await inTurn(id, signal, async (parent, line) => {
      await line.ask(["begin", parent.depth + 1], signal);
      // What it was begun in may have ended meanwhile, and undoes this with itself.
      if (over || parent.ending) throw dbGone();
      return (parent.child = node(parent, line));
    });
    // A task cancelled as this is handed to it never learns its number, and the transaction
    // would keep everything after it waiting. One cancelled before this line has had its
    // signal already, and it won't come again.
    if (signal?.aborted) {
      await rollback(n.id);
      throw dbFail("Busy");
    }
    signal?.addEventListener("abort", () => {
      if (!n.used && nodes.has(n.id)) rollback(n.id).catch(() => {});
    });
    return n.id;
  };
  // A transaction that is to end, once what was asked on it before is done. After that nothing
  // more can be.
  const ending = async (id) => {
    const n = find(id);
    if (n.parent === null) throw dbFail("Refused", "that `Db` isn't a transaction");
    // One inside it that is ending already is waited for, as a statement is.
    if (n.child !== null && !n.child.ending) throw dbFail("Refused", "a transaction begun inside that one is still open");
    if (n.busy && (await n.queue.wait(Infinity, undefined, waits)) === undefined) throw dbGone();
    n.busy = true;
    if (over || n.ending) {
      pass(n);
      throw dbGone();
    }
    n.ending = true;
    return n;
  };
  const undo = async (n) => {
    if (!n.lost && n.line.open) await n.line.ask(["rollback", n.depth]);
  };
  // Saved, or, if it throws, undone. A reader elsewhere can hold it up, so it is tried for as
  // long as a statement is; nothing else runs on the transaction meanwhile.
  const commit = async (id) => {
    const n = await ending(id);
    try {
      if (n.lost || !n.line.open) throw lose(n);
      const until = dbClock() + wait;
      for (let i = 0; ; i++) {
        if (n.unwanted) throw dbFail("Busy");
        try {
          await n.line.ask(["commit", n.depth]);
          return void n.told?.("ok");
        } catch (why) {
          // Its process is gone, and nobody knows whether it was saved first.
          if (!n.line.lives()) n.told?.("stopped");
          if (why.name !== "Busy" || dbClock() >= until) throw why;
        }
        await locks.wait(DB_RETRY[i] ?? 50, undefined, waits);
        if (over) throw dbOver();
      }
    } catch (e) {
      if (!over) await undo(n).catch(() => {});
      throw e;
    } finally {
      drop(n);
    }
  };
  const rollback = async (id) => {
    const n = await ending(id);
    try {
      await undo(n);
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
  const abandon = async (n) => {
    if (over || n === undefined) return;
    // One being saved tells by itself how that went, and isn't tried again.
    if (n.ending) return void (n.unwanted = true);
    // Closed at once, with those inside it, the innermost last: nothing more can be asked of
    // them, and whatever comes after waits for the parent's turn. One that is ending by itself
    // goes on to do so, and the one it is in has its turn when it has.
    const all = [];
    for (let at = n; at !== null && !at.ending; at = at.child) all.push(at);
    const inner = all[all.length - 1];
    for (const at of all) {
      at.ending = true;
      at.queue.end();
    }
    // What is being asked on it now ends first, and nobody will hear its answer.
    if (inner.child === null) inner.line.stop();
    if (inner.busy) await inner.queue.wait(Infinity, undefined, waits);
    try {
      if (!over) await undo(n);
    } catch {
      // Then the line isn't given to anyone else.
    }
    for (const at of all.reverse()) drop(at);
  };
  const beginHeld = async (id, which, signal) => {
    if (held.get(which) !== null) throw dbFail("Refused", "a transaction needs a ticket of its own");
    // One line for the whole of it, which says whether what was done in it was saved.
    const over = hooks.began?.({ db: "transaction" }, nodes.get(id)?.told?.n);
    let made;
    try {
      made = await begin(id, signal);
    } catch (e) {
      over?.(signal?.aborted ? "undone" : e.name);
      throw e;
    }
    const n = nodes.get(made);
    if (n !== undefined) n.told = over;
    // It ended while this waited for its turn.
    if (held.get(which) !== null) {
      abandon(nodes.get(made));
      throw dbFail("Busy");
    }
    held.set(which, made);
    return made;
  };

  const close = () => {
    if (over) return;
    over = true;
    const mine = [...nodes.values()].filter((n) => n.depth === 1).map((n) => n.line);
    nodes.clear();
    for (const end of [...waits]) end(undefined);
    // A statement that runs is stopped, and a transaction that is open is undone. A line that
    // `asking` holds and that isn't asked is given back by whoever asked it.
    for (const line of [...mine, ...asking]) {
      if (line.asked()) line.end();
      else if (mine.includes(line)) pool.give(line);
    }
    leave();
  };
  return { __proto__: null, open, query, first, execute, begin, commit, rollback, ticket, hold, beginHeld, close };
};

/**
 * Why a program can't start with the database it is given, or null: there is none, or it isn't
 * the one the program was checked against. `{ why, behind }`: `behind` if migrating is all it
 * needs. Said before anything runs, to whoever can put it right. Any other trouble is the
 * program's to hear of, from `Db.Open`. The connection this makes is the program's first.
 */
const dbUnready = async (given, reads) => {
  const pool = dbPoolOf(given, reads);
  try {
    pool.join();
    await pool.ready();
    return null;
  } catch (e) {
    if (e.behind !== undefined) {
      const names = e.behind.map((name) => `\`${name}\``);
      return { why: `the database is without ${names.length === 1 ? `migration ${names[0]}` : `${names.length} migrations, from ${names[0]} on`}`, behind: true };
    }
    if (e.name === "WrongSchema") return { why: e.message, behind: false };
    return e.message.startsWith("there is no database yet") ? { why: "there is no database yet", behind: true } : null;
  } finally {
    pool.leave();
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

// @region db-migrate: `cairn db`'s own. No program carries it.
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
 * milliseconds. What it throws has a `backup` too, if the copy was kept. `half` is told of a
 * file that is only worth keeping once the change is saved, and `saving` that it is about to be.
 */
const migrate = async ({ file, root, migrations, open, wait = DB_WAIT, now = Date.now, half = () => {}, saving = () => {} }) => {
  const fs = await import("node:fs");
  const { dirname } = await import("node:path");
  const files = await dbFiles(migrations);
  const sqlite = await dbDriver(open);
  const given = { Database: dbClass(sqlite), copy: sqlite?.backup, files, wait, now, half, sure: saving };
  let folders = [];
  try {
    for (;;) {
      const { path, made } = await dbPlace(file, root, true);
      if (made) {
        // An empty file is a new database too: a program that only looked can have left it.
        if (fs.statSync(path).size === 0) await dbAhead(path, given);
        return await dbChange(path, given);
      }
      if (files.length === 0) return { applied: [], backup: null };
      if (!fs.existsSync(dirname(path))) {
        // Those that aren't there, innermost first. What `mkdirSync` says it made is spelled
        // in another way on Windows, and can't be compared with anything.
        const missing = [];
        for (let at = dirname(path); !fs.existsSync(at); at = dirname(at)) missing.push(at);
        try {
          if (fs.mkdirSync(missing[0], { recursive: true }) !== undefined) folders = missing;
        } catch {
          throw dbError("Unavailable", "the folder for the database's file can't be made");
        }
        continue;
      }
      const done = await dbMake(path, given);
      if (done !== null) return done;
    }
  } catch (e) {
    // The folders made for it go too, if nothing is in them.
    try {
      for (const at of folders) fs.rmdirSync(at);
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
  given.half(part);
  try {
    await dbAhead(part, given);
    const done = await dbChange(part, given);
    // Closed, it is all in the one file, or the rest of it would be left behind here.
    if (fs.existsSync(`${part}-wal`)) throw dbError("Unavailable", "the new database couldn't be finished");
    try {
      fs.linkSync(part, path);
    } catch (e) {
      if (e?.code === "EEXIST") return null;
      // A disk with no links (FAT, some on a network): made in its place, which is as safe but
      // for the empty file that one stopped half way leaves.
      await dbAhead(path, given);
      return await dbChange(path, given);
    }
    return done;
  } finally {
    for (const left of ["", "-journal", "-wal", "-shm"]) fs.rmSync(`${part}${left}`, { force: true });
  }
};

// How a connection that applies migrations is opened.
const DB_CHANGING = { limits: { attach: 0 }, guard: dbMigrationGuard, keys: false };

// A new database keeps what is being saved in a file beside it (WAL) until that is whole. So
// one that reads doesn't hold up one that saves: as SQLite does by itself, nothing could be
// saved for as long as somebody's slow question ran. The file says so of itself from then on.
const dbAhead = async (path, { Database, wait }) => {
  const c = await dbPatient(wait, () => dbConnect(Database, path, { reads: false, ...DB_CHANGING }));
  try {
    // A disk that can't share memory between two processes, as some on a network, stays as it was.
    c.ask("pragma journal_mode = wal");
  } finally {
    c.close();
  }
};

// Applies them to the file at `path`. They run in one transaction that takes the lock before
// it looks at what was applied. So two of these at once can't both apply one, the copy is of
// the database as they found it, and a failure in the last undoes the first.
const dbChange = async (path, { Database, copy, files, wait, now, half, sure }) => {
  const connect = (reads) => dbPatient(wait, () => dbConnect(Database, path, { reads, ...DB_CHANGING }));
  const c = await connect(false);
  let backup = null;
  let saving = false;
  try {
    await dbPatient(wait, () => c.exec("begin immediate"));
    const state = dbState(c);
    const pending = await dbPending(state, files);
    if (pending.length === 0) return { applied: [], backup: null };
    backup = state.schema.length === 0 && state.applied.length === 0 ? null : await dbCopy(copy, connect, path, now(), half);
    await dbApply(c, pending, () => BigInt(now()));
    if (backup !== null) sure();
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

// What a copy made at a time is called, after the database's own name.
const dbStamp = (at) => `.backup-${new Date(at).toISOString().replace(/[-:]/g, "").replace(".", "-")}`;

// A copy of the whole database, its WAL included, read through a second connection while the
// first holds the lock, so that it can't change. The empty file is made first, with the
// original's permissions, and only if there is none of that name. It gets a backup's name when
// it is whole: one stopped half way can't be opened, and looked like any other.
const dbCopy = async (backup, connect, path, at, half) => {
  const fs = await import("node:fs");
  const { basename } = await import("node:path");
  const to = `${path}${dbStamp(at)}`;
  const part = `${to}.partial`;
  const failed = () => dbError("Unavailable", "the database couldn't be copied first, so nothing was applied");
  if (typeof backup !== "function") throw failed();
  let from;
  let made = false;
  try {
    if (fs.existsSync(to)) throw failed();
    fs.closeSync(fs.openSync(part, "wx", fs.statSync(path).mode & 0o777));
    made = true;
    half(part);
    from = await connect(true);
    await backup(from.made, part);
    fs.renameSync(part, to);
    half(to);
  } catch {
    if (made) fs.rmSync(part, { force: true });
    throw failed();
  } finally {
    from?.close();
  }
  return basename(to);
};

/**
 * Copies the whole database, as it is at one moment, while others read it and save to it, and
 * gives `{ name, bytes }`. `to` is where: a file, a folder for it, or null for beside the
 * database. It takes no file's place, and has its name only when it is whole and was looked
 * over. The migrations aren't asked about: a copy is wanted most when something is wrong.
 */
const backUp = async ({ file, root, to, open, wait = DB_WAIT, now = Date.now, making = () => {}, naming = () => {} }) => {
  const fs = await import("node:fs");
  const { basename, dirname, join, resolve, sep } = await import("node:path");
  const { pathToFileURL } = await import("node:url");
  const { randomUUID } = await import("node:crypto");
  const no = (why) => dbError("Unavailable", why);
  const sqlite = await dbDriver(open);
  const Database = dbClass(sqlite);
  if (typeof sqlite?.backup !== "function") throw no("this host's SQLite can't copy a database: Node 24.20 or later can");
  const { path } = await dbPlace(file, root, false);
  const { size, mode } = fs.statSync(path);
  if (size === 0) throw no("the database is an empty file, so there is nothing to copy");
  const name = `${basename(path)}${dbStamp(now())}`;
  const nowhere = () => no("the folder for the copy isn't there");
  const taken = () => no("there is something under that name already, and it was left as it is");
  // What the system says of the copy's place, which isn't said of the database.
  const placing = (f) => {
    try {
      return f();
    } catch (e) {
      if (typeof e?.syscall !== "string") throw e;
      if (e.code === "ENOENT") throw nowhere();
      if (e.code === "EEXIST") throw taken();
      const denied = "its folder can't be written to";
      const why = { ENOTDIR: "what would be its folder is a file", ENAMETOOLONG: "its name is too long", ENOSPC: "the disk is full", EACCES: denied, EPERM: denied, EROFS: denied }[e.code] ?? "the system refused it";
      throw no(`the copy can't be put there: ${why}`);
    }
  };
  const there = (p) => fs.lstatSync(p, { throwIfNoEntry: false }) !== undefined;
  // Whole, or SQLite would read one that begins with `file:` as an address with options.
  let at = to === null ? join(dirname(path), name) : resolve(to);
  const within = to !== null && placing(() => fs.statSync(at, { throwIfNoEntry: false })?.isDirectory() === true);
  if (within) at = join(at, name);
  // A folder on a disk that isn't there today, say. A file of its name would look like a copy.
  else if (to !== null && (to.endsWith("/") || to.endsWith(sep))) throw nowhere();
  const folder = placing(() => fs.realpathSync.native(dirname(at)));
  // SQLite would take a file of such a name for the database's own unfinished writes.
  const own = ["-journal", "-wal", "-shm"].map((end) => `${path}${end}`.toLowerCase());
  if (own.includes(join(folder, basename(at)).toLowerCase())) throw no("SQLite keeps a file of its own under that name, beside the database");
  if (placing(() => there(at))) throw taken();
  const part = join(folder, `${basename(path)}.${randomUUID()}.partial`);
  const undo = () => {
    for (const left of ["", "-journal", "-wal", "-shm"]) fs.rmSync(`${part}${left}`, { force: true });
  };
  const connect = (place) => dbPatient(wait, () => dbConnect(Database, place, { reads: true, limits: { attach: 0 }, guard: () => false, keys: true }));
  let from;
  let copy;
  try {
    // Its owner may write to it until it is whole, and then it is as the database is.
    placing(() => fs.closeSync(fs.openSync(part, "wx", (mode & 0o777) | 0o600)));
    making(undo);
    from = await connect(path);
    // One look at the database, held until the copy is made. Without it, each save by somebody
    // else would make SQLite begin the copy again, and a busy database would never be copied.
    await dbPatient(wait, () => {
      from.exec("begin");
      try {
        from.ask("select count(*) from sqlite_schema");
      } catch (e) {
        from.exec("rollback");
        throw e;
      }
    });
    try {
      await sqlite.backup(from.made, part);
    } catch (e) {
      // It has two files open, and says which failed of neither. It writes to one of them.
      const why = { 8: "it can't be written to", 10: "a disk failed", 13: "its disk is full", 14: "it can't be opened" }[e?.errcode & 0xff];
      throw why === undefined ? e : no(`the copy couldn't be made: ${why}`);
    }
    // Let go of before the copy is read, which takes as long again: until then the database
    // can't tidy what is saved to it, and one that keeps a journal lets nobody save.
    from.close();
    from = undefined;
    // Nobody else has it, so it is read with nothing made beside it.
    const itself = pathToFileURL(part);
    itself.search = "immutable=1";
    copy = await connect(itself);
    const [[said]] = copy.ask("pragma quick_check(1)");
    if (said !== "ok") throw dbError("Failed", "the copy doesn't hold together, so the database may be damaged, and the copy wasn't kept");
    copy.close();
    copy = undefined;
    // Whoever gave up while it was read is heard before it has its name. That is two turns of
    // the loop: what is left of this one may be past the place where a signal is heard.
    for (let turn = 0; turn < 2; turn++) await new Promise((go) => setImmediate(go));
    naming();
    if ((mode & 0o600) !== 0o600) placing(() => fs.chmodSync(part, mode & 0o777));
    placing(() => {
      try {
        // A link takes no file's place, as a rename would.
        fs.linkSync(part, at);
      } catch (e) {
        if (e?.code === "EEXIST" || there(at)) throw taken();
        // A disk with no links, as most that are carried about.
        fs.renameSync(part, at);
      }
    });
    return { name: basename(at), whole: at, within, moved: dirname(path) !== fs.realpathSync.native(dirname(resolve(root, file))), bytes: fs.statSync(at).size };
  } catch (e) {
    throw dbFailure(e);
  } finally {
    copy?.close();
    from?.close();
    undo();
  }
};
// @end db-migrate

export { OWN_DB, makeDb, dbThere, dbUnready, migrate, plan, backUp };
