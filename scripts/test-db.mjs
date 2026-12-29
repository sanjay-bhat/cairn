// Tries the host's half of `Std.Db` (decision 0113) by itself: `codegen/db.mjs` and
// `codegen/db-sqlite.mjs`, with no compiler and no program. Every attack in section 5 of
// docs/research/2026-12-23-database-plan.md is here, from a module that was tampered with.
//
//   node scripts/test-db.mjs              run on this host (`deno run -A`, or `bun`, as well)
//   node scripts/test-db.mjs --processes  the same, each database asked through real processes
//   node scripts/test-db.mjs --defences   take each defence out in turn, and see a test fail
//   node scripts/test-db.mjs --measure    how long a slow statement holds the thread, and more
//
// Node 24.20 or later; `--from <folder>` tries the two files in another folder.
import { spawn } from "node:child_process";
import * as fs from "node:fs";
import { join } from "node:path";
import { args, option, SOURCE, self, said, sleep, read, write, roots, folder, open, ready, raw, live, program, opened, tests, test, same, ADD, NAMES, COUNT, n, migrate } from "./test-db-kit.mjs";
import "./test-db-statements.mjs";
import "./test-db-transactions.mjs";
import "./test-db-backup.mjs";
import { CHILD as PROCESSES } from "./test-db-process.mjs";

const only = option("--only");

const CHILD = {
  ...PROCESSES,
  // Adds rows, each in a transaction that reads how many there are first: two that both read
  // before either wrote would write the same number. Nothing says whose turn it is: one that
  // asks every 50 ms can miss each moment the others leave, so it waits longer than they need
  // for all of theirs (20 s was too short on a slow Windows disk).
  write: async (root, w, each, wait = 300_000) => {
    const [db, h] = await opened([ADD, COUNT], { root, wait: +wait });
    for (let i = 0; i < +each; i++) {
      const t = await db.begin(h);
      const age = await n(db, t, 1);
      await db.execute(t, 0, `["${w}-${i}",null,${age}]`);
      await db.commit(t);
    }
    console.log("done");
  },
  migrate: async (root) => {
    const migrations = JSON.parse(fs.readFileSync(join(root, "slow.json"), "utf8"));
    console.log((await migrate({ file: "app.db", root, migrations, open })).applied.length);
  },
};

// Each defence, and the code without it: `without` changes text that is in one place. A run
// with any of these must fail.
const without = (name, ...changes) => ({ name, changes });
const cut = (name, from, to = "") => without(name, [from, to]);
// By the test that must fail.
const DEFENCES = {
  "one connection for a run, and the same `Db` each time it is asked for": [cut("one connection", "(opening ??= connect())", "(opening = connect())")],
  "the loader is handed its functions, and closes them when the run ends": [cut("the loader's end closes it", "hooks.atEnd(close);")],
  "whether a transaction was saved isn't known where its process went as it was": [
    cut("it isn't called undone", 'if (!n.line.lives()) n.told?.("stopped");', ""),
  ],
  "a `begin` cancelled at any moment leaves nothing open": [cut("a `begin` cancelled as it is made", "    if (signal?.aborted) {\n", "    if (false) {\n")],
  "what is asked of one `Db` is done in the order it was asked, though somebody else is saving": [
    cut("the turn is kept while the lock is waited for", "        await locks.wait(Math.min(DB_RETRY[tries]", "        pass(n);\n        if (n.busy) await n.queue.wait(Infinity);\n        n.busy = true;\n        await locks.wait(Math.min(DB_RETRY[tries]"),
  ],
  "those that wait have their turns one after another, and none is forgotten": [
    cut("one is given its turn at a time", "for (const end of waiting) {\n        end(got);\n        return true;", "for (const end of [...waiting]) end(got);\n      if (waiting.size > 0) {\n        return true;"),
    cut("the turn is the next one's when one has had its own", "    } finally {\n      if (n.child === null) pass(n);\n    }", "    } finally {\n    }"),
  ],
  "a copy has a backup's name only when it is whole": [cut("a copy half made is named so", "const part = `${to}.partial`;", "const part = to;")],
  "what is only half made is told of while it is, and that the change is about to be saved": [
    cut("a new database half made is told of", "  given.half(part);\n"),
    cut("a copy half made is told of", "    half(part);\n"),
    cut("a copy whose change isn't saved is told of", "    half(to);\n"),
    cut("that the change is about to be saved is said", "    if (backup !== null) sure();\n"),
  ],
  "a migration's line endings may change, as git changes them on Windows": [cut("the hash is of `\\n`", 'text.replaceAll("\\r\\n", "\\n")', "text")],
  "a section that isn't one is refused": [cut("the section's version", "if (given.v !== 1 || given.dialect !== \"sqlite\") throw", "if (false) throw"), cut("a type that isn't one", "if (!DB_TYPES.has(v)) throw", "if (false) throw")],
  "a number that names no statement, or the wrong sort, is refused": [cut("a statement's number", "if (!isInteger(i) || i < 0 || i >= statements.length) throw", "if (false) throw"), cut("`execute` is for a statement that writes", "if (!s.writes) throw dbRefused", "if (false) throw dbRefused")],
  "a file outside the project is refused, whatever its path says": [
    cut("a path outside the project", "const within = (p) => {", "const within = (p) => {\n    return p;"),
    without("a link out of the project", ["within(real(asked))", "within(asked)"]),
    cut("a link to nothing", 'if (there !== undefined) throw refused("is a link to nothing")', 'if (false) throw refused("is a link to nothing")'),
  ],
  "a `file:` address, a special name and what isn't a file are refused": [
    cut("a `file:` address", "if (/^file:|^:|\\0/i.test(file)) throw", "if (false) throw"),
    cut("what isn't a file", "if (folder || !fs.statSync(found).isFile()) throw", "if (false) throw"),
  ],
  "without a grant the program ends": [
    cut("a program with no grant", 'if (!hooks.granted("Db.Read")) hooks.panic', "if (false) hooks.panic"),
  ],
  "under `Db.Read` nothing that writes is prepared, whatever the module says of it": [
    cut("the authorizer refuses a write under `Db.Read`", "if (reads || base", "if (base"),
  ],
  "under `Db.Read` the file is open for reading only, and so is one in memory": [
    without("a file is open for reading only", ["readOnly: reads", "readOnly: false"], ['trusted_schema = off; pragma query_only = ${reads ? "on" : "off"}', "trusted_schema = off"]),
  ],
  "a statement that lies about what it does is refused": [
    cut("a statement's kind", "if ((table !== undefined) !== s.writes) throw", "if (false) throw"),
    cut("a statement's columns", "if (columns !== s.columns.length) throw", "if (false) throw"),
    cut("a statement's parameters, one too many", "tooFar(made, count + 1) !== 25", "false"),
    cut("a statement's parameters, one too few", "(count > 0 && tooFar(made, count) !== 18)", "false"),
  ],
  "more than one statement, or none, is refused": [
    cut("one statement", "if (whole !== s.sql) throw", "if (false) throw"),
    cut("a zero character in a statement", 'if (s.sql.includes("\\0")) throw', "if (false) throw"),
  ],
  "`vacuum into` copies nothing out": [
    cut("a statement that asks nothing", "if (!seen.rows) throw", "if (false) throw"),
  ],
  "nothing but reading and writing rows is allowed": [
    cut("the authorizer refuses everything else", "    return false;\n  };\n\n  // Prepares", "    return does !== 19;\n  };\n\n  // Prepares"),
  ],
  "SQLite's own tables, the tool's, and tables that run code can't be read or written": [
    cut("the authorizer refuses other tables' writing", 'base !== "main" || !tables.has(a)', 'base !== "main"'),
    cut("the authorizer refuses other tables' reading", '(tables.has(a) || a === "json_each") && ', ""),
  ],
  "a function that isn't on the list is refused, and so is `with recursive`": [
    cut("the authorizer refuses functions", "return DB_FUNCTIONS.has(b);", "return true;"),
    without("the authorizer is there", ["ours || asks(does, a, b, base) ? DB_ALLOW : DB_DENY", "ours || asks(does, a, b, base) ? DB_ALLOW : DB_ALLOW"], ["if (!asked) throw", "if (false) throw"]),
  ],
  "extensions are off, attaching is limited to none, and the engine is on its guard": [
    cut("attaching is limited to none", "  attach: 0,\n", ""),
    cut("the engine's defensive mode", "apply(enableDefensive, made, [true])", "apply(enableDefensive, made, [false])"),
    cut("extensions are off", "allowExtension: false", "allowExtension: true"),
    cut("the schema isn't trusted", "trusted_schema = off", "trusted_schema = on"),
  ],
  "a host that can't hold a program to its grant is refused": [
    cut("a host's authorizer is tried", 'if (!asked) throw dbError', "if (false) throw dbError"),
    cut("a host's authorizer and limits are looked for", "if (!held) throw", "if (false) throw"),
    cut("a host's failures are looked for", "if (!told) throw", "if (false) throw"),
    cut("a host's limits are looked at", "c.made.limits[name] !== limits[name]", "false"),
    cut("a test's limits are looked at", "dbHeld(c, limits, keys);\n    c.guard", "c.guard"),
  ],
  "a statement too long, or too deep, is refused": [
    cut("the longest statement", "sqlLength: 150_000", "sqlLength: 900_000"),
    cut("the deepest expression", "exprDepth: 250", "exprDepth: 1000"),
    cut("the most parameters", "variableNumber: 1_000", "variableNumber: 32766"),
  ],
  "a database short of a migration, or ahead of the program, is WrongSchema": [
    cut("the applied migrations are compared", "if (m.sha256 !== a.sha256) throw", "if (false) throw"),
    cut("a migration the program doesn't know", "if (m === undefined) throw wrong", "if (m === undefined) continue; if (false) throw wrong"),
    cut("a migration that wasn't applied", "if (pending.length > 0) {\n      const why", "if (false) {\n      const why"),
    cut("two of one number", "if (i > 0 && out[i].number === out[i - 1].number) throw", "if (false) throw"),
  ],
  "tables changed by hand are WrongSchema, under any name": [
    cut("tables changed by hand", "if (there === undefined || there[2] !== r[2] || there[3] !== r[3]) throw", "if (there === undefined) throw"),
    cut("a table or an index taken away by hand", "const there = now.get(dbThing(r));", "const there = now.get(dbThing(r)) ?? r;"),
    cut("a trigger added by hand", "if (trigger !== undefined) throw", "if (false) throw"),
    cut("a trigger under the tool's name", "/^sqlite_/i.test(name) || ", "/^(sqlite_|_cairn)/i.test(name) || "),
    cut("the list that is kept is looked at", "if (!Array.isArray(list) || !list.every(row)) throw", "if (!Array.isArray(list)) return []; if (false) throw"),
    cut("the list that is kept can't go missing", 'has("_cairn_migrations") || has("_cairn_schema") ?', 'has("_cairn_schema") ?'),
    cut("another program's file isn't taken over", "if (applied.length === 0 && schema.length > 0) throw", "if (false) throw"),
  ],
  "what another tool adds is let be, and no program can name it": [
    cut("a program's tables are its migrations' own", 'state.made.filter((r) => r[0] === "table"', 'state.schema.filter((r) => r[0] === "table"'),
    cut("what another tool added isn't kept as a migration's", " && !others.has(dbThing(r)));", ");"),
  ],
  "a journal that names another file is never handed to SQLite": [
    cut("a journal's end is looked at", "  throw dbRefused(\"the journal beside the database's file names", "  if (false) throw dbRefused(\"the journal beside the database's file names"),
    cut("a journal that isn't a file", "if (!there.isFile()) throw", "if (there.isDirectory()) return; if (false) throw"),
  ],
  "tables changed while the program runs are WrongSchema, and a grant still holds": [
    cut("a change while the program runs", 'if (c.ask("pragma schema_version")[0][0] !== version)', "if (false)"),
  ],
  "values go in and come out exactly": [
    cut("whole numbers are exact on the way in", "? BigInt(digits) : null", "? BigInt(Number(digits)) : null"),
    cut("whole numbers are exact on the way out", 'case "long":\n      if (typeof v !== "bigint") throw wrong("isn\'t a whole number");\n      return `${v}`', 'case "long":\n      if (typeof v !== "bigint") throw wrong("isn\'t a whole number");\n      return `${Number(v)}`'),
  ],
  "a value that isn't of its type is refused, never converted": [
    cut("64 bits on the way in", "if (n === null || !dbLong(n)) throw wrong(\"a whole number of 64", "if (n === null) throw wrong(\"a whole number of 64"),
    cut("32 bits on the way in", "if (n === null || !dbInt(n)) throw", "if (n === null) throw"),
    cut("finite on the way in", "if (n - n !== 0) throw", "if (false) throw"),
    cut("half a character", " || !v.isWellFormed()", ""),
    cut("a zero character in a value", 'if (v.includes("\\0")) throw', "if (false) throw"),
    cut("too many values", 'throw dbRefused("a statement was given too many values")', "return out"),
    cut("what follows the values", "if (DB_SPACE.lastIndex !== text.length) throw", "if (false) throw"),
  ],
  "a moment is stored as whole milliseconds, any part of one dropped towards the past": [
    cut("a moment's range on the way out", 'typeof v !== "bigint" || !dbLong(dbInstantOut(v))', 'typeof v !== "bigint"'),
    cut("a moment before 1970", ": ns / 1_000_000n - 1n", ": ns / 1_000_000n"),
  ],
  "a list is one value, and an empty one is none": [
    cut("a `null` in a list", 'if (v === null) throw dbRefused(`${which} is a list', 'if (false) throw dbRefused(`${which} is a list'),
  ],
  "a column that isn't what the program's type says is Failed, and names no value": [
    cut("32 bits on the way out", 'typeof v !== "bigint" || !dbInt(v)', 'typeof v !== "bigint"'),
    cut("finite on the way out", 'typeof v !== "number" || v - v !== 0', 'typeof v !== "number"'),
    cut("a bool is 0 or 1", "if (v !== 0n && v !== 1n) throw", "if (false) throw"),
    cut("null where there may be none", "if (!optional) throw", "if (false) throw"),
  ],
  "too many rows, or too many bytes, is TooLarge, and reading stops there": [
    cut("the most rows", "if (out.length === DB_ROWS) throw", "if (false) throw"),
    cut("the most bytes", "if (bytes > DB_BYTES) throw", "if (false) throw"),
    cut("bytes, not letters", "bytes += dbBytes(piece)", "bytes += piece.length"),
  ],
  "a value too long is TooLarge": [
    cut("the longest value", "length: 16_000_000", "length: 900_000_000"),
  ],
  "a statement that writes and then answers too much, or wrongly, writes nothing": [
    cut("what is written is undone with its answer", "if (!s.writes) return watched();", "if (true) return watched();"),
  ],
  "each failure is its own case, and says nothing of the values": [
    without("foreign keys are on", ["enableForeignKeyConstraints: keys", "enableForeignKeyConstraints: false"], ["(keys ? 1n : 0n)", "0n"]),
    cut("the longest pattern", "likePatternLength: 1_000", "likePatternLength: 50_000"),
    cut("a check's SQL isn't repeated", "/^\\w+$/.test(name) ? ", "true ? "),
  ],
  "what was begun on a ticket is undone when its holder ends, whatever is open": [
    cut("a transaction ends with its holder", "        abandon(n);\n", ""),
    cut("what is inside it ends with it", "at !== null && !at.ending; at = at.child) all.push(at);", "at === n; at = null) all.push(at);"),
    cut("a holder that ended while it waited", "    if (held.get(which) !== null) {\n", "    if (false) {\n"),
    cut("a ticket is for one transaction", 'if (held.get(which) !== null) throw dbFail("Refused", "a transaction needs', 'if (false) throw dbFail("Refused", "a transaction needs'),
  ],
  "a transaction goes on after one inside it gave up, and each hears of its own": [
    cut("one that is ending is waited for", "if (n.child !== null && !n.child.ending) throw", "if (n.child !== null) throw"),
  ],
  "one that is ending is waited for by the one it is in, whoever ends that": [
    cut("one that is ending by itself goes on to", "at !== null && !at.ending; at", "at !== null; at"),
  ],
  "a commit that waits for a reader is given up when nobody wants it": [
    cut("a commit nobody wants isn't tried again", 'if (n.unwanted) throw dbFail("Busy");', ""),
  ],
  "a statement beside a transaction waits for it, and never joins it": [
    cut("a statement beside a transaction waits", "      if (n.child === null) pass(n);", "      pass(n);"),
  ],
  "a wait that is over is Busy, and the thread was free meanwhile": [
    cut("a wait ends", "ms === Infinity ? undefined", "true ? undefined"),
  ],
  "a `Db` that is closed, wrong, or another program's is refused": [
    cut("a `Db` is one of this run's", 'if (over || n === undefined || n.ending) throw', "if (n === undefined) return [...nodes.values()][0]; if (over || n.ending) throw"),
    cut("a `Db`'s number can't be guessed", "do getRandom(pick);", "do pick[0] = (nodes.size + 1) * 2;"),
  ],
  "a transaction ended out of order is refused, and stays as it was": [
    cut("a transaction inside is ended first", "if (n.child !== null && !n.child.ending) throw", "if (false) throw"),
    cut("the connection isn't a transaction", "if (n.parent === null) throw", "if (false) throw"),
  ],
  "a transaction the database ended itself saves nothing after": [
    cut("a transaction the database ended", "if (n.lost || (n.depth > 0 && !n.line.open)) throw lose(n);", ""),
  ],
  "one inside another is kept or undone as its commit said, whenever its holder ends": [
    cut("a commit that fails is undone", "if (!over) await undo(n).catch(() => {});", ""),
  ],
  "a task cancelled while it waits runs nothing, and leaves no transaction behind": [
    cut("a cancelled task's transaction", "if (!n.used && nodes.has(n.id)) rollback", "if (false) rollback"),
    cut("a cancelled task stops waiting", '        among?.add(end);\n        signal?.addEventListener("abort", stop);\n', "        among?.add(end);\n"),
  ],
  "when the run ends everything is undone and closed, and nothing waits on": [
    cut("the run's end wakes what waits", "for (const end of [...waits]) end(undefined);", ""),
  ],
  "a lock someone else holds is waited for, with the thread free, and then Busy": [
    cut("a lock is waited for", 'if (why.name !== "Busy" || signal?.aborted || dbClock() >= until) throw why;', "throw why;"),
    cut("SQLite doesn't wait itself", "timeout: 0,", "timeout: 200,"),
    cut("a commit is tried again", 'if (why.name !== "Busy" || dbClock() >= until) throw why;\n        }\n        await locks.wait(DB_RETRY', "throw why;\n        }\n        await locks.wait(DB_RETRY"),
    cut("a statement while it commits", "n === undefined || n.ending) throw", "n === undefined) throw"),
  ],
  "two processes writing at once lose nothing": [
    cut("the lock is taken at once", 'reads ? "begin" : "begin immediate"', '"begin"'),
  ],
  "a statement that runs too long is stopped, and the program goes on meanwhile and after": [
    cut("the watch looks at the time", 'if (performance.now() - since > limit) stop("time");', ""),
    cut("the watch is woken", "Atomics.notify(bell, 1);", ""),
  ],
  "a transaction whose statement was stopped is undone, and nothing after it is saved by itself": [
    cut("the program stays for an answer", "      holds(true);\n", ""),
  ],
  "what a stopped statement wrote is undone, and the disk has its room back": [
    cut("the room beside the database is given back", 'c.exec("pragma journal_size_limit = 16777216");', ""),
  ],
  "a program that has ended has all that it saved in the one file": [
    cut("each is told when the program has nothing left to do", 'process.on("beforeExit", dbLast);', ";"),
    cut("the program stays until it has closed", "    closed();\n    holds(true);\n", "    closed();\n"),
    cut("they end one after another", "      return new CorePromise((resolve) => (gone.then(resolve), late.then(resolve)));\n", ""),
  ],
  "a program that may start no process is told what to add": [
    cut("Node's own refusal is told apart", 'e?.code === "ERR_ACCESS_DENIED"', "false"),
  ],
  "nobody who reads holds up one who saves, however long they read": [
    cut("what is saved is written beside the file", 'c.ask("pragma journal_mode = wal");', ""),
  ],
  "an empty file in the database's place becomes one like any new one": [
    cut("it is told apart from one that was made before", "if (fs.statSync(path).size === 0) await dbAhead(path, given);", ""),
  ],
  "a statement that sorts more than there is room for is stopped, and writes no file to do it": [
    cut("the watch looks at the memory", 'if (process.memoryUsage.rss() - before > room) stop("memory");', ""),
    cut("what is sorted stays in memory", 'c.exec("pragma temp_store = 2");', ""),
  ],
  "a cancelled task's statement is stopped, and one that is nearly done isn't": [
    cut("a cancelled statement is stopped", 'signal?.addEventListener("abort", line.stop);', ""),
    cut("one that is nearly done isn't", "    }, DB_GRACE);", "    }, 0);"),
  ],
  "a write that was cancelled before it was over is never saved, though it had the time to be": [
    cut("a write is saved if it is still wanted", "if (alone && watch.wanted !== undefined && !(await watch.wanted())) throw", "if (false) throw"),
    cut("what the program has said is read first", "for (let i = 0; i < 2; i++) await new Promise(setImmediate);", ""),
    cut("each statement is wanted until it isn't", "      unwanted = false;\n", ""),
  ],
  "one cancelled as it gets a process is never asked": [
    cut("a signal that has come already", '    if (signal?.aborted) throw dbFail("Busy");\n    signal?.add', "    signal?.add"),
  ],
  "a statement is stopped or saved, never both": [
    cut("the watch says so before it stops one", "if (Atomics.compareExchange(bell, 0, last, last + 1) !== last) return;", ""),
    cut("one that is stopped goes no further", "if (Atomics.compareExchange(bell, 0, rung, rung + 1) !== rung) Atomics.wait(bell, 2, 0);", "Atomics.compareExchange(bell, 0, rung, rung + 1);"),
  ],
  "two things asked of one process at once get neither's answer": [
    cut("one thing is asked at a time", "      if (waits !== null) {\n        kill();", "      if (false) {\n        kill();"),
  ],
  "a database is opened again after its processes were let go": [
    cut("one that was told to close is over", "    closed();\n    holds(true);\n", "    holds(true);\n"),
  ],
  "runs that end with a transaction open are undone, and cost nobody a process": [
    cut("a transaction left open is undone", '      line.ask(["rollback", 1]).then(', "      line.end();\n      CorePromise.reject().then("),
  ],
  "opening a database waits for nobody who uses it": [
    cut("opening waits for no process to be free", "    if (lines.size > 0) return;\n    const waits = openers", "    if (lines.size > 0) return void give(await take(Infinity, undefined, among));\n    const waits = openers"),
  ],
  "what a stopped write left is put right at once, for a program that may only read": [
    cut("another is started in place of one that was stopped", "(lines.size === 0 || line.broken)", "lines.size === 0"),
  ],
  "a transaction whose holder ends while a statement of it runs is undone": [
    cut("a statement nobody will hear of is stopped", "    if (inner.child === null) inner.line.stop();\n", ""),
  ],
  "what is begun as its holder ends is undone with it": [
    cut("what is begun in what has ended", "if (over || parent.ending) throw dbGone();", ""),
  ],
  "runs of one program share their processes, and a slow statement of one is the others' business no more": [
    cut("the run's end closes it", "pool.give(line);\n    }\n    leave();\n", "pool.give(line);\n    }\n"),
    cut("another process is started for those that wait", "if (queue.waiting.size > 0 && starting === 0 && lines.size < most) grow();", ""),
    cut("the processes end when no run is left", "else dbLater(end, linger)?.unref?.();", ""),
    cut("runs share their processes", "if (of === undefined || memory) return", "return"),
  ],
  "four slow statements at once keep the next one waiting, and no longer than it waits for anything": [
    without("the most processes", ["starting > 0 || lines.size >= most) return;", "starting > 0) return;"], ["starting === 0 && lines.size < most) grow();", "starting === 0) grow();"]),
  ],
  "a process ended by someone else costs what it was asked, and no more": [
    cut("another is started in place of the last", "if (users > 0 && line.used && (lines.size === 0 || line.broken) && starting === 0 && !line.last) grow();\n      else crowd();", "crowd();"),
  ],
  "one that is on its way out is handed to nobody": [
    cut("one that was killed is asked nothing more", "!over && !killed && child.connected", "!over && child.connected"),
  ],
  "nor is one that was ended from outside, between the end of its channel and its own": [
    cut("nor one whose channel has ended", "!over && !killed && child.connected", "!over && !killed"),
  ],
  "a transaction on one that was ended is over, whatever the last answer was": [
    cut("nothing is open on one that was killed", "line.open = open && !killed;", "line.open = open;"),
  ],
  "a process that is ended as soon as it starts isn't started for ever": [
    cut("one that did nothing isn't replaced", "line.used && ", ""),
  ],
  "one the system can't end holds up nobody for ever": [
    cut("whoever asked it is told", "        closed();\n        holds(false);\n        resolve();", "        holds(false);\n        resolve();"),
    cut("the program ends without it", "        closed();\n        holds(false);\n        resolve();", "        closed();\n        resolve();"),
    cut("the others are closed after it", "          leaves().then(resolve);\n", "          leaves();\n"),
    cut("one that doesn't close is ended", "          child.kill(\"SIGKILL\");\n          leaves()", "          leaves()"),
  ],
  "a program with no file left to open goes on, and asks again once it has": [
    cut("nothing is asked of what never was", "if (child.stdin === undefined) {", "if (false) {"),
  ],
  "what was saved is in the one file, though a program that may only read goes on": [
    cut("what was saved goes into the one file", '        c.exec("pragma wal_checkpoint(truncate)");\n', ""),
    cut("what wasn't is out of the way first", '        if (c.made.isTransaction) c.exec("rollback");\n        c.exec("pragma wal', '        c.exec("pragma wal'),
  ],
  "the processes are told nothing of the program's environment, and a signal to stop doesn't end them": [
    cut("an environment of its own", "env: { ELECTRON_RUN_AS_NODE", "env: { ...process.env, ELECTRON_RUN_AS_NODE"),
    cut("a signal doesn't end it", "process.on(name, () => {});", ""),
  ],
  "a program that ends leaves no process, however it ends and whatever they were doing": [
    cut("the watch looks for the program", 'if (gone()) stop("alone");', ""),
  ],
  "the watch covers a statement, and never the saving of what it wrote": [
    cut("the saving isn't watched", '      c.exec(alone ? "commit"', '      watch.begin();\n      c.exec(alone ? "commit"'),
  ],
  "`migrate` applies what is pending, in order, with a copy made first": [
    cut("`migrate` copies first", "? null : await dbCopy", "? null : false && await dbCopy"),
    cut("a copy is as private as the file", ", fs.statSync(path).mode & 0o777", ""),
  ],
  "`plan` leaves nothing beside a database in WAL mode, and reads what is in the WAL": [
    cut("a WAL's files aren't made to read it", "head[18] === 2 && ", "head[18] === 3 && "),
    cut("a WAL that is there is read", "&& !fs.existsSync(`${path}-wal`)", ""),
  ],
  "a database made for the first time is there whole or not at all": [
    cut("a new database is made beside its place", "const done = await dbMake(path, given);", "const done = await dbChange(path, given);"),
    cut("it takes no file's place", "fs.linkSync(part, path);", "fs.renameSync(part, path);"),
    cut("the folders made for it go too", "for (const at of folders) fs.rmdirSync(at);", ""),
    cut("and none that was there", "!fs.existsSync(at); at = dirname(at)) missing", "at !== dirname(at); at = dirname(at)) missing"),
  ],
  "a folder that would be made outside the project isn't": [
    cut("a folder outside the project", "above = (await dbPlace(path.dirname(asked), root, true, true)).path;", "return { path: asked, made: false };"),
  ],
  "what another command makes while this one looks for it is found": [
    cut("a file made meanwhile is looked for again", "if (there?.isSymbolicLink() === false && again < 100) return", "if (false) return"),
    cut("a folder made meanwhile will do", "if (folder && fs.statSync(found).isDirectory()) return", "if (false) return"),
  ],
  "no copy, no migration": [
    cut("a copy takes no one's name", 'if (fs.existsSync(to)) throw', 'if (false) throw'),
    cut("a copy that failed isn't left", "if (made) fs.rmSync", "if (false) fs.rmSync"),
  ],
  "a database somebody saves to without a pause is copied, as it was at one moment": [
    cut("one look is held while it is copied", 'from.exec("begin");\n      try {\n        from.ask("select count(*) from sqlite_schema");', "try {"),
  ],
  "a database that keeps a journal is copied too, and one that is locked is waited for": [
    cut("a look that failed is given up", '        from.exec("rollback");\n        throw e;', "        throw e;"),
  ],
  "a backup is all there was, what is still beside the file included, and changes nothing": [
    cut("a backup is as private as the file", 'fs.openSync(part, "wx", (mode & 0o777) | 0o600)', 'fs.openSync(part, "wx")'),
  ],
  "a backup goes where it is told, and takes nothing's place": [
    cut("a backup's name is given by a link", "fs.linkSync(part, at);", "fs.renameSync(part, at);"),
    cut("a folder that isn't there is no file's name", 'else if (to !== null && (to.endsWith("/") || to.endsWith(sep))) throw nowhere();'),
  ],
  "a backup never has a name that SQLite would read as the database's own": [
    cut("SQLite's own names", "if (own.includes(", "if (false && own.includes("),
  ],
  "a disk that has no links gets its backup, and still keeps what is there": [
    cut("a rename looks first", 'if (e?.code === "EEXIST" || there(at)) throw', 'if (e?.code === "EEXIST") throw'),
  ],
  "a copy that doesn't hold together isn't kept, nor one that stopped half way": [
    cut("a backup is looked over", 'if (said !== "ok") throw', "if (false) throw"),
    cut("one that failed isn't left", "    undo();\n  }\n};\n// @end", "  }\n};\n// @end"),
  ],
  "a database that may only be read has a copy that may only be read": [
    cut("a copy is written before it is only read", "(mode & 0o777) | 0o600", "mode & 0o777"),
    cut("and is then as the database is", "if ((mode & 0o600) !== 0o600) placing(", "if (false) placing("),
  ],
  "the database is let go of before the copy is read, and giving up then is heard": [
    cut("it is let go of at once", "    from.close();\n    from = undefined;\n    // Nobody", "    // Nobody"),
    cut("whoever says stop is heard", "    for (let turn = 0; turn < 2; turn++) await new Promise((go) => setImmediate(go));\n"),
  ],
  "who says stop while the copy is read is heard before it has its name": [
    cut("whether to go on is asked last", "    naming();\n"),
    ...(process.platform === "win32" ? [] : [cut("a signal is heard by the second turn", "for (let turn = 0; turn < 2; turn++) await new Promise((go) => setImmediate(go));", "await new Promise((go) => setImmediate(go));")]),
  ],
  "where there is no database, nothing is made": [
    cut("an empty file is no database", "if (size === 0) throw", "if (false) throw"),
  ],
  "the first failure undoes them all": [
    cut("the copy goes when nothing was changed", "if (backup !== null && !saving) (await", "if (false) (await"),
    cut("references are checked after migrating", "if (broken !== undefined) throw", "if (false) throw"),
  ],
  "a migration may change tables, indexes and rows, and nothing else": [
    cut("a migration is held to tables and rows", "if (!DB_MIGRATES.has(does)) return false;", ""),
    cut("a migration can't reach the tool's tables", 'return !/^_cairn/i.test(a ?? "") && ', "return "),
    cut("a migration can't change them through an index", '!(second && /^_cairn/i.test(b ?? ""))', "true"),
    cut("a migration can't take the tool's names", "if (own.some((r) => /^_cairn/i.test(r[1]))) throw", "if (false) throw"),
    cut("a zero character in a migration", 'if (text.includes("\\0")) throw', "if (false) throw"),
    cut("a migration can't load an extension", 'return b !== "load_extension"', "return true"),
  ],
  "the usual ways to change a table work, and keep what refers to it": [
    without("references aren't followed while migrating", ["guard: dbMigrationGuard, keys: false };", "guard: dbMigrationGuard, keys: true };"]),
  ],
  "a migration changed, missing, or slipped in before one that was applied is refused": [
    cut("a migration out of order", "if (m.number < last && ", "if (false && "),
  ],
  "two runs of `migrate` at once apply each migration once": [
    cut("`migrate` locks before it looks", 'c.exec("begin immediate"));\n    const state', 'c.exec("begin"));\n    const state'),
  ],
  "a test's database is held to 100 MB, and says so": [
    cut("the most a test's database holds", 'c.exec("pragma max_page_count = 25600");', 'c.exec("pragma max_page_count = 100000");'),
  ],
  "a test's database is the program's once its migrations are in": [
    cut("a test's program has its own limits", "for (const name of Object.keys(limits)) c.made.limits[name] = limits[name];\n    c.exec", "limits = {};\n    c.exec"),
    cut("a test's program under `Db.Read` only reads", 'c.exec(`pragma query_only = ${reads ? "on" : "off"}`);', ""),
    without("a test's references are checked", ['c.exec(`pragma foreign_keys = ${keys ? "on" : "off"}`);\n    dbHeld(c, limits, keys);', ""]),
    cut("a test's program has no migration's rights", "c.guard(guard);", "c.guard((...a) => guard(...a) || dbMigrationGuard(...a));"),
  ],
};

const defences = async () => {
  const files = ["db.mjs", "db-sqlite.mjs", "db-engine.mjs"];
  const from = Object.fromEntries(files.map((f) => [f, fs.readFileSync(join(SOURCE, f), "utf8")]));
  const all = Object.entries(DEFENCES).flatMap(([by, list]) => list.map((d) => ({ ...d, by })));
  let kept = 0;
  // Every text is looked for first, so that a change to the code is known at once.
  const lost = [];
  for (const { name, changes } of all) {
    for (const [a] of changes) {
      const places = files.reduce((k, f) => k + from[f].split(a).length - 1, 0);
      if (places !== 1) lost.push(`"${name}": its code is in ${places} places:\n${a}`);
    }
  }
  if (lost.length > 0) throw new Error(lost.join("\n"));
  // A few at a time, and told in their order.
  const left = all.filter((d) => only === undefined || d.name.includes(only) || d.by.includes(only)).map((d) => ({ ...d, told: undefined }));
  const each = async ({ name, by, changes }) => {
    const now = { ...from };
    for (const [a, b] of changes) {
      for (const f of files) now[f] = now[f].replace(a, () => b);
    }
    const dir = folder();
    for (const f of files) fs.writeFileSync(join(dir, f), now[f]);
    // Its own folders go in this one, so that they are taken away even if it has to be stopped.
    const child = spawn(process.execPath, [self, "--from", dir, "--first", "--only", by], { stdio: ["ignore", "pipe", "ignore"], env: { ...process.env, TMPDIR: dir }, detached: true });
    // With what it started, which may have lost what would have stopped it.
    const end = () => {
      try {
        process.kill(-child.pid, "SIGKILL");
      } catch {}
    };
    const slow = setTimeout(end, 8_000);
    const { code, out } = await said(child);
    clearTimeout(slow);
    end();
    const why = /^not ok: (.*)$/m.exec(out)?.[1];
    if (code === 0) kept++;
    return (code === 0 ? `STILL PASSES without: ${name}` : `ok: without "${name}", "${by}" ${why === undefined ? "hangs" : "fails"}`);
  };
  let next = 0;
  let told = 0;
  const some = async () => {
    while (next < left.length) {
      const mine = left[next++];
      mine.told = await each(mine);
      while (left[told]?.told !== undefined) console.log(left[told++].told);
    }
  };
  // A test that always fails would seem to need every defence: with nothing taken out, all pass.
  const whole = async () => {
    const child = spawn(process.execPath, [self, ...(only === undefined ? [] : ["--only", only])], { stdio: ["ignore", "pipe", "pipe"] });
    let err = "";
    child.stderr.on("data", (d) => (err = `${err}${d}`.slice(-4000)));
    const { code, out } = await said(child);
    return code === 0 ? undefined : `${out}${err}(it ended with ${code ?? child.signalCode})`;
  };
  const [wrong] = await Promise.all([whole(), some(), some(), some()]);
  if (wrong !== undefined) {
    console.log(`\nWith nothing taken out:\n${wrong}`);
    return 1;
  }
  console.log(kept === 0 ? `\nok: each of ${all.length} defences is needed by its test` : `\n${kept} can be taken out unseen.`);
  return kept === 0 ? 0 : 1;
};

const measure = async () => {
  const ms = (t) => `${(performance.now() - t).toFixed(1)} ms`;
  const root = await ready();
  raw(root, "with recursive c (x) as (select 1 union all select x + 1 from c where x < 10000) insert into pairs select x, x, null from c; insert into people (name) select 'n' || a from pairs");
  const slow = (k) => read(`select count(*) from pairs a, pairs b where a.a <= ${k} and b.a + 0 <= ${k} and a.b + 0 < b.b + 0`, "", "n:long");
  const from = performance.now();
  const [db, h] = await opened([slow(1000), slow(3000), slow(10000), read("select id, name from people where id = ?1", "long", "id:long name:string"), read("select id, name from people", "", "id:long name:string"), write("update people set age = 1 where id = ?1", "long")], { root });
  console.log(`opened in ${ms(from)}`);
  for (const [i, k] of [[0, "1,000"], [1, "3,000"], [2, "10,000"]]) {
    let ticks = 0;
    const timer = setInterval(() => ticks++, 1);
    await sleep(10);
    const before = ticks;
    const t = performance.now();
    await db.query(h, i, "[]");
    console.log(`joining ${k} rows to ${k} with no index: ${ms(t)}, and a timer due every millisecond ran ${ticks - before} times`);
    clearInterval(timer);
  }
  let t = performance.now();
  for (let i = 0; i < 20_000; i++) await db.first(h, 3, `[${(i % 9999) + 1}]`);
  console.log(`20,000 rows by their key, one at a time: ${ms(t)}`);
  t = performance.now();
  await db.query(h, 4, "[]");
  console.log(`10,000 rows in one answer: ${ms(t)}`);
  t = performance.now();
  for (let i = 0; i < 300; i++) await db.execute(h, 5, `[${i + 1}]`);
  console.log(`300 writes, each saved by itself: ${ms(t)}`);
  const w = await db.begin(h);
  t = performance.now();
  for (let i = 0; i < 20_000; i++) await db.execute(w, 5, `[${(i % 9999) + 1}]`);
  await db.commit(w);
  console.log(`20,000 writes in one transaction: ${ms(t)}`);
  await opened([NAMES]);
  t = performance.now();
  for (let i = 0; i < 1000; i++) (await opened([ADD, NAMES]))[0].close();
  console.log(`1,000 databases for tests: ${ms(t)}`);
};

// A host whose SQLite doesn't do what the rest is built on is refused, which is all there is to
// try on it.
const served = async () => {
  try {
    await opened([]);
    return true;
  } catch (e) {
    if (typeof Deno === "undefined" && typeof Bun === "undefined") return true;
    console.log(e.message);
    if (e.name !== "Unavailable") throw e;
    return false;
  }
};

let failures = 0;
let count = 0;
// What is being tried, for a run that ends in the middle of it.
let now;
process.on("exit", (code) => {
  if (code !== 0 && now !== undefined) console.error(`ended with ${code} in: ${now}`);
});
let code = 0;
try {
  if (args.includes("--child")) {
    const at = args.indexOf("--child");
    await CHILD[args[at + 1]](...args.slice(at + 2));
  } else if (args.includes("--defences")) code = await defences();
  else if (args.includes("--measure")) await measure();
  else if (!(await served())) console.log("ok: refused on this host, as it must be");
  else {
    for (const [name, f] of tests.filter(([name]) => only === undefined || name.includes(only))) {
      count++;
      now = name;
      try {
        await f();
      } catch (e) {
        failures++;
        console.log(`not ok: ${name}\n     ${e.stack?.split("\n").filter((l) => !/db(-sqlite)?\.mjs:\d+:\d+\)?$/.test(l) || l.includes("async file")).slice(0, 4).map((l) => l.slice(0, 200)).join("\n     ")}`);
        if (args.includes("--first")) break;
      }
      for (const db of live) db.close();
      live.clear();
    }
    now = undefined;
    console.log(failures === 0 ? `ok: ${count} tests` : `${failures} of ${count} tests failed`);
    code = failures === 0 ? 0 : 1;
  }
} finally {
  for (const db of live) db.close();
  for (const root of roots) fs.rmSync(root, { recursive: true, force: true });
}
process.exitCode = code;
if (args.includes("--first")) process.exit(code);
