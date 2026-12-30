// SQLite for `Std.Db`, shut tight: how `db-engine.mjs` opens it, what crosses to and from it,
// how its failures read, and what `cairn db migrate` and a test do to it. `db.mjs` is the
// program's half, and says how the three are joined to the loader.
//
// No message made here holds a value, a path or a statement's text.

const apply = Reflect.apply;
const isInteger = Number.isInteger;
const asIntN = BigInt.asIntN;
const CorePromise = Promise;

const dbParse = JSON.parse;
const dbQuote = JSON.stringify;
const dbTimer = globalThis.setTimeout;
const dbUntimer = globalThis.clearTimeout;
const dbNow = performance.now.bind(performance);
const dbUtf8 = new TextEncoder();
const dbSubtle = globalThis.crypto?.subtle;
const dbDigest = dbSubtle?.digest;

// How much a run may read into one answer, and how long a statement waits for its turn.
const DB_ROWS = 100_000;
const DB_BYTES = 64_000_000;
const DB_WAIT = 5_000;
// SQLite's own limits. The longest value, or row, is `length`; nothing may be attached. A
// `like` pattern can come from whoever uses the program, and a long one is slow to match.
// None is under what the compiler accepts (a test in `db.rs` holds them to it).
const DB_LIMITS = {
  __proto__: null,
  length: 16_000_000,
  sqlLength: 150_000,
  column: 500,
  exprDepth: 250,
  compoundSelect: 64,
  functionArg: 100,
  attach: 0,
  likePatternLength: 1_000,
  variableNumber: 1_000,
};
// How long to leave a lock someone else holds before asking again, in milliseconds.
const DB_AGAIN = [1, 2, 5, 10, 20];

// The functions a statement may call: those the compiler accepts, and no others (a test in
// `db.rs` holds the two lists together). None reads a file or a random number. A date's read
// the clock when they are given `'now'`, which the compiler refuses: a program needs `Clock`
// for that, and passes what it got as a value.
const DB_FUNCTIONS = new Set(
  ("abs avg coalesce count date datetime glob group_concat ifnull iif instr julianday length like lower ltrim max min nullif " +
    "replace round rtrim strftime substr substring sum time total trim unixepoch upper").split(" "),
);

// What SQLite's authorizer is told is about to happen, by its numbers, which are fixed.
const DB_DOES = { __proto__: null, createIndex: 1, createTable: 2, delete: 9, dropIndex: 10, dropTable: 11, insert: 18, read: 20, select: 21, update: 23, alterTable: 26, reindex: 27, function: 31 };
const DB_ALLOW = 0;
const DB_DENY = 1;

const dbOurs = new WeakSet();
const dbError = (name, message = "") => {
  const e = new Error(message);
  e.name = name;
  dbOurs.add(e);
  return e;
};
const dbRefused = (why) => dbError("Refused", why);

// The names in a message of SQLite's that are the schema's own, for a message that says
// nothing it can't vouch for. Any other text is dropped: it may quote a value.
const DB_SAYS = [
  [/^no such (table|column|function): "?([\w.]+)"?/, (m) => `there is no ${m[1]} \`${m[2]}\``],
  [/^table "?(\w+)"? already exists$/, (m) => `there is a table \`${m[1]}\` already`],
  [/^index "?(\w+)"? already exists$/, (m) => `there is an index \`${m[1]}\` already`],
  [/^duplicate column name: (\w+)$/, (m) => `there is a column \`${m[1]}\` already`],
  [/^near "(\w+)": syntax error$/, (m) => `it isn't SQL near \`${m[1]}\``],
  [/^not authorized to use function: (\S+)$/, (m) => `it may not call \`${m[1]}\``],
  [/^incomplete input$/, () => "it stops before it is finished"],
  [/^integer overflow$/, () => "a whole number went past 64 bits"],
  [/^malformed JSON$/, () => "a text read as JSON isn't JSON"],
  [/^LIKE or GLOB pattern too complex$/, () => `a \`like\` pattern is longer than ${DB_LIMITS.likePatternLength} bytes`],
];
const dbSays = (e) => {
  const text = typeof e?.message === "string" ? e.message : "";
  for (const [shape, say] of DB_SAYS) {
    const m = shape.exec(text);
    if (m !== null) return say(m);
  }
  return `SQLite's error ${isInteger(e?.errcode) ? e.errcode : "has no number"}`;
};
// What follows "... constraint failed: ", which is names from the schema.
const dbNamed = (e) => /constraint failed: (.+)$/s.exec(e.message)?.[1] ?? "";

// A failure as a case of `DbError`, by SQLite's extended result code. `table` is the one
// the statement writes, when it is known, and `held` says that it has a `limit` the compiler
// wrote so that one below zero stops it.
const dbFailure = (e, table, held) => {
  if (e !== null && typeof e === "object" && dbOurs.has(e)) return e;
  const code = e?.errcode;
  if (!isInteger(code)) return dbError("Failed", "the database's driver refused a call");
  switch (code) {
    case 1555: // PRIMARYKEY
    case 2067: // UNIQUE
    case 2579: // ROWID
      return dbError("Duplicate", dbNamed(e).replace(/^index '(.*)'$/s, "$1"));
    case 787: // FOREIGNKEY
      return dbError("BrokenReference");
    case 1299: // NOTNULL
      return dbError("CheckFailed", `\`${dbNamed(e)}\` may not be null`);
    case 275: {
      // CHECK: its name, or, for one with none, its SQL, which isn't repeated.
      const name = dbNamed(e);
      const on = table === undefined ? "" : ` on \`${table}\``;
      return dbError("CheckFailed", /^\w+$/.test(name) ? `the check \`${name}\`${on}` : `a check${on} that has no name`);
    }
    case 3091: // DATATYPE
      return dbError("Failed", "a value isn't of its column's type");
    case 1544: // READONLY_DIRECTORY
      return dbError("Unavailable", "the database's folder can't be written to, and a database in WAL mode needs that even to be read");
    case 264: // READONLY_RECOVERY
    case 776: // READONLY_ROLLBACK
    case 1288: // READONLY_CANTINIT
      return dbError("Unavailable", "the last write to the database didn't finish: a run granted `Db` puts it right");
  }
  switch (code & 0xff) {
    case 5: // BUSY
    case 6: // LOCKED
      return dbError("Busy");
    case 18: // TOOBIG
      return dbError("TooManyBytes", `${DB_LIMITS.length}`);
    case 23: // AUTH
      return dbRefused("the run isn't granted that");
    case 17: // SCHEMA
      return dbError("WrongSchema", "the database's tables changed while the program ran");
    case 19: // any other constraint
      return dbError("CheckFailed", "a rule of the database's");
    case 20: // MISMATCH: such a `limit`, or a whole number that has grown past 64 bits
      return held ? dbRefused("a `limit` is below zero, which SQLite takes for every row, or past 64 bits") : dbError("Failed", "a value isn't of its column's type");
    case 3: // PERM
    case 14: // CANTOPEN
      return dbError("Unavailable", "the database's file can't be opened");
    case 7: // NOMEM
      return dbError("Unavailable", "there isn't enough memory");
    case 8: // READONLY
      return dbError("Unavailable", "the database's file can't be written to");
    case 10: // IOERR
      return dbError("Unavailable", "the disk failed");
    case 11: // CORRUPT
      return dbError("Unavailable", "the database's file is damaged");
    case 13: // FULL
      return dbError("Unavailable", "the disk is full, or a test's database is over 100 MB");
    case 26: // NOTADB
      return dbError("Unavailable", "the database's file isn't a SQLite database");
  }
  return dbError("Failed", dbSays(e));
};

const dbHash = async (text) => {
  if (dbDigest === undefined) throw dbError("Unavailable", "this host has no Web Cryptography (`crypto.subtle`)");
  const bytes = new Uint8Array(await apply(dbDigest, dbSubtle, ["SHA-256", dbUtf8.encode(text)]));
  let hex = "";
  for (let i = 0; i < bytes.length; i++) hex += (bytes[i] < 16 ? "0" : "") + bytes[i].toString(16);
  return hex;
};

// ---- Values, in and out ----

// An `Instant` crosses as whole nanoseconds since 1970, as Cairn holds one, and is stored as
// whole milliseconds. A part of a millisecond is dropped, towards the past, as
// `t.UnixMilliseconds` drops it. These two lines are the only place that knows.
const dbInstantIn = (ns) => (ns >= 0n || ns % 1_000_000n === 0n ? ns / 1_000_000n : ns / 1_000_000n - 1n);
const dbInstantOut = (ms) => ms * 1_000_000n;

const dbLong = (v) => asIntN(64, v) === v;
const dbInt = (v) => asIntN(32, v) === v;

// Reads a call's values: a JSON array with one item for each parameter, `null`, a scalar, or
// for a list an array of scalars. By hand, since `JSON.parse` rounds a whole number past
// 2^53. Each is held to the type the statement declares for it; nothing is converted.
const DB_SPACE = /[ \t\n\r]*/y;
const DB_NUMBER = /-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?/y;
const DB_WORDS = [["null", null], ["true", true], ["false", false]];

const dbValues = (text, params) => {
  const wrong = () => dbRefused("a statement's values aren't JSON");
  if (typeof text !== "string") throw wrong();
  let at = 0;
  const eat = (c) => {
    DB_SPACE.lastIndex = at;
    DB_SPACE.test(text);
    if (text[DB_SPACE.lastIndex] !== c) return false;
    at = DB_SPACE.lastIndex + 1;
    return true;
  };
  // One scalar: `null`, a boolean, a string, or a number as `{ digits }`.
  const scalar = () => {
    if (eat('"')) {
      const from = at - 1;
      for (;;) {
        const end = text.indexOf('"', at);
        if (end < 0) throw wrong();
        let slashes = 0;
        while (text[end - 1 - slashes] === "\\") slashes++;
        at = end + 1;
        if (slashes % 2 === 0) break;
      }
      try {
        return dbParse(text.slice(from, at));
      } catch {
        throw wrong();
      }
    }
    // `eat` skipped no space it didn't use, so it is skipped here.
    DB_SPACE.lastIndex = at;
    DB_SPACE.test(text);
    at = DB_SPACE.lastIndex;
    for (const [word, value] of DB_WORDS) {
      if (text.startsWith(word, at)) {
        at += word.length;
        return value;
      }
    }
    DB_NUMBER.lastIndex = at;
    const m = DB_NUMBER.exec(text);
    // What a program's NaN or infinity comes as: JSON has neither, and a column mayn't.
    if (m === null) throw /^-?(?:NaN|Infinity)/.test(text.slice(at, at + 9)) ? dbRefused("a statement was given a value that isn't a finite number") : wrong();
    at = DB_NUMBER.lastIndex;
    return { digits: m[0] };
  };
  const out = [];
  if (!eat("[")) throw wrong();
  for (let i = 0; i < params.length; i++) {
    if (i > 0 && !eat(",")) throw dbRefused("a statement was given too few values");
    const { type, list } = params[i];
    const which = `value ${i + 1} of a statement`;
    if (!list) {
      const v = scalar();
      out.push(v === null ? null : dbFits(type, v, which));
      continue;
    }
    // A list is bound as one JSON text, which the statement reads with `json_each`.
    if (!eat("[")) throw dbRefused(`${which} isn't a list`);
    const items = [];
    if (!eat("]")) {
      do {
        const v = scalar();
        if (v === null) throw dbRefused(`${which} is a list with a \`null\` in it`);
        const fit = dbFits(type, v, which);
        items.push(typeof fit === "string" ? dbQuote(fit) : typeof fit === "bigint" || !isInteger(fit) ? `${fit}` : dbReal(fit));
      } while (eat(","));
      if (!eat("]")) throw wrong();
    }
    out.push(`[${items.join(",")}]`);
  }
  if (!eat("]")) throw dbRefused("a statement was given too many values");
  DB_SPACE.lastIndex = at;
  DB_SPACE.test(text);
  if (DB_SPACE.lastIndex !== text.length) throw wrong();
  return out;
};
// A `double` that is whole, as JSON that SQLite reads as a real number.
const dbReal = (n) => (/e/.test(`${n}`) ? `${n}` : `${n}.0`);

// A value as SQLite is given it, if it is of the type declared.
const dbFits = (type, v, which) => {
  const wrong = (why) => dbRefused(`${which} isn't ${why}`);
  const digits = v !== null && typeof v === "object" ? v.digits : null;
  const whole = () => (digits !== null && digits.length <= 20 && /^-?[0-9]+$/.test(digits) ? BigInt(digits) : null);
  switch (type) {
    case "long": {
      const n = whole();
      if (n === null || !dbLong(n)) throw wrong("a whole number of 64 bits");
      return n;
    }
    case "int": {
      const n = whole();
      if (n === null || !dbInt(n)) throw wrong("a whole number of 32 bits");
      return n;
    }
    case "instant": {
      const n = whole();
      if (n === null || !dbLong(n)) throw wrong("a moment");
      return dbInstantIn(n);
    }
    case "double": {
      const n = digits === null ? NaN : Number(digits);
      if (n - n !== 0) throw wrong("a finite number");
      return n;
    }
    case "bool":
      if (typeof v !== "boolean") throw wrong("true or false");
      return v ? 1n : 0n;
    default:
      // Half of a surrogate pair has no UTF-8, and would be stored as another character.
      if (typeof v !== "string" || !v.isWellFormed()) throw wrong("text that can be stored");
      // SQLite's `length` stops at one, and Node 24.15 reads no further back.
      if (v.includes("\0")) throw dbRefused(`${which} has a zero character in it`);
      return v;
  }
};

// A column of a row as JSON, if it holds what the program's type for it says.
const dbWrite = ({ key, type, optional }, v) => {
  const wrong = (why) => dbError("Failed", `the column \`${key}\` ${why}`);
  if (v === null) {
    if (!optional) throw wrong("is null, and the program's type for it isn't optional");
    return "null";
  }
  switch (type) {
    case "long":
      if (typeof v !== "bigint") throw wrong("isn't a whole number");
      return `${v}`;
    case "int":
      if (typeof v !== "bigint" || !dbInt(v)) throw wrong("isn't a whole number of 32 bits");
      return `${v}`;
    case "bool":
      if (v !== 0n && v !== 1n) throw wrong("isn't 0 or 1, as a `bool` is stored");
      return v === 1n ? "true" : "false";
    case "instant":
      if (typeof v !== "bigint" || !dbLong(dbInstantOut(v))) throw wrong("isn't a moment an `Instant` can hold");
      return `${dbInstantOut(v)}`;
    case "double":
      // `coalesce(price, 0)` gives a whole number: one a `double` holds exactly is one.
      if (typeof v === "bigint" && BigInt(Number(v)) === v) return `${v}`;
      if (typeof v !== "number" || v - v !== 0) throw wrong("isn't a finite number");
      return `${v}`;
    default:
      if (typeof v !== "string") throw wrong("isn't text");
      return dbQuote(v);
  }
};
const dbBytes = (s) => (/[^\x00-\x7f]/.test(s) ? dbUtf8.encode(s).length : s.length);

// ---- The section ----

const DB_TYPES = new Set(["long", "int", "double", "string", "bool", "instant"]);

// The module's list, copied and checked for its shape only. What it says of a statement is
// checked against SQLite later.
const dbSection = (given) => {
  const wrong = () => dbRefused("the program's list of statements can't be read");
  const list = (v) => {
    if (!Array.isArray(v)) throw wrong();
    return v;
  };
  const text = (v) => {
    if (typeof v !== "string") throw wrong();
    return v;
  };
  const type = (v) => {
    if (!DB_TYPES.has(v)) throw wrong();
    return v;
  };
  if (given === null || typeof given !== "object") throw wrong();
  if (given.v !== 1 || given.dialect !== "sqlite") throw dbRefused("the program's list of statements is for another database, or a newer host");
  const migrations = list(given.migrations).map((m) => ({ number: m?.number, name: text(m?.name), sha256: text(m?.sha256) }));
  const statements = list(given.statements).map((s) => {
    if (!["select", "insert", "update", "delete"].includes(s?.kind)) throw wrong();
    return {
      sql: text(s.sql),
      writes: s.kind !== "select",
      params: list(s.params).map((p) => ({ type: type(p?.type), list: p.list === true })),
      columns: list(s.columns).map((c, i) => ({
        key: text(c?.key),
        type: type(c.type),
        optional: c.null === true,
        before: `${i === 0 ? "{" : ","}${dbQuote(c.key)}:`,
      })),
      made: null,
      table: undefined,
    };
  });
  return { migrations: dbInOrder(migrations), statements };
};

// ---- The file ----

const DB_NONE = "there is no database yet: `cairn db migrate --apply` makes it";

// The database's file as it really is, with every link in its path followed, if that is in
// the project's folder. SQLite opens what a link points at, and reads `file:` addresses and
// `:memory:`, so none of those may reach it. With `making`, neither the file nor its folder
// need be there yet. `folder` asks for a folder on the way to it.
const dbPlace = async (file, root, making, folder = false, again = 0) => {
  const refused = (why) => dbRefused(`the database's file ${why}`);
  if (typeof file !== "string" || typeof root !== "string" || file === "") throw dbError("Unavailable", "the host names no file for the database");
  if (/^file:|^:|\0/i.test(file)) throw refused("must be named by its path");
  const fs = await import("node:fs");
  const path = await import("node:path");
  const real = fs.realpathSync.native;
  let base;
  try {
    base = real(root);
  } catch {
    throw dbError("Unavailable", "the project's folder isn't there");
  }
  const within = (p) => {
    const from = path.relative(base, p);
    if (from === "" || from === ".." || from.startsWith(`..${path.sep}`) || path.isAbsolute(from)) throw refused("is outside the project's folder");
    return p;
  };
  const asked = path.resolve(base, file);
  try {
    const found = within(real(asked));
    if (folder && fs.statSync(found).isDirectory()) return { path: found, made: true };
    if (folder || !fs.statSync(found).isFile()) throw refused("isn't a file");
    dbJournal(fs, `${found}-journal`);
    return { path: found, made: true };
  } catch (e) {
    if (dbOurs.has(e)) throw e;
    if (e?.code !== "ENOENT") throw dbError("Unavailable", "the database's file can't be reached");
  }
  // Not there a moment ago, and there now: another command has just made it.
  const there = fs.lstatSync(asked, { throwIfNoEntry: false });
  if (there?.isSymbolicLink() === false && again < 100) return dbPlace(file, root, making, folder, again + 1);
  // A link that points at nothing is there: SQLite would make what it points at.
  if (there !== undefined) throw refused("is a link to nothing");
  let above;
  try {
    above = real(path.dirname(asked));
  } catch {
    if (!making) throw dbError("Unavailable", DB_NONE);
    // Where the folder would be made is held to the project in the same way.
    above = (await dbPlace(path.dirname(asked), root, true, true)).path;
  }
  const place = within(path.join(above, path.basename(asked)));
  if (!making) throw dbError("Unavailable", DB_NONE);
  return { path: place, made: false };
};

// What a write that didn't finish left beside the file, which SQLite undoes when it opens it.
// Such a journal can end with another file's name and these bytes, for a write to several
// databases at once, and some versions of SQLite then delete that file, wherever it is. No
// connection of this one's ever has two databases. So one that ends so came from elsewhere.
const DB_JOURNAL_ENDS = [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7];
const dbJournal = (fs, path) => {
  const there = fs.lstatSync(path, { throwIfNoEntry: false });
  if (there === undefined) return;
  // A pipe would be waited on for ever.
  if (!there.isFile()) throw dbRefused("the journal beside the database's file isn't a file");
  let file;
  try {
    file = fs.openSync(path, "r");
    const { size } = fs.fstatSync(file);
    const end = new Uint8Array(8);
    if (size < 8 || fs.readSync(file, end, 0, 8, size - 8) < 8) return;
    for (let i = 0; i < 8; i++) if (end[i] !== DB_JOURNAL_ENDS[i]) return;
  } catch (e) {
    // Whoever was writing is done.
    if (e?.code === "ENOENT") return;
    throw dbError("Unavailable", "the journal beside the database's file can't be read");
  } finally {
    if (file !== undefined) fs.closeSync(file);
  }
  throw dbRefused("the journal beside the database's file names a file of another program's, and opening the database could delete it");
};

// ---- A connection ----

const dbTurn = (ms) => new CorePromise((resolve) => dbTimer(resolve, ms));

// Asks again while someone else holds the lock, without holding up the thread: SQLite's own
// wait would stop everything else the program does.
const dbPatient = async (wait, f, over) => {
  const until = dbNow() + wait;
  for (let i = 0; ; i++) {
    try {
      return f();
    } catch (e) {
      const why = dbFailure(e);
      if (why.name !== "Busy" || dbNow() >= until) throw why;
    }
    await dbTurn(DB_AGAIN[i] ?? 50);
    if (over?.()) throw dbRefused("the run is over");
  }
};

// That a connection keeps its limits, and checks references or doesn't, as it was asked to.
const dbHeld = (c, limits, keys) => {
  for (const name of Object.keys(limits)) {
    if (c.made.limits[name] !== limits[name]) throw dbError("Unavailable", "this host's SQLite doesn't keep its limits: Node 24.20 or later does");
  }
  if (c.ask("pragma foreign_keys")[0][0] !== (keys ? 1n : 0n)) throw dbError("Unavailable", "this host's SQLite doesn't check references");
};

// Opens SQLite with everything shut, and `guard` asked before each thing a statement would
// do. `mine` runs the host's own SQL, for which `guard` isn't asked. The authorizer stays on
// for as long as the connection does: SQLite prepares a statement again when a table changes.
const dbConnect = (Database, place, { reads, limits, guard, keys }) => {
  let asks = guard;
  let made;
  try {
    made = new Database(place, {
      open: true,
      readOnly: reads,
      enableForeignKeyConstraints: keys,
      enableDoubleQuotedStringLiterals: false,
      allowExtension: false,
      timeout: 0,
      readBigInts: true,
      returnArrays: true,
      defensive: true,
      limits,
    });
  } catch (e) {
    throw isInteger(e?.errcode) ? dbFailure(e) : dbError("Unavailable", "this host's SQLite can't be opened as `Std.Db` needs: Node 24.20 or later can");
  }
  const { prepare, exec, setAuthorizer, enableDefensive, enableLoadExtension, close } = made;
  let ours = false;
  const c = {
    made,
    mine: (f) => {
      ours = true;
      try {
        return f();
      } finally {
        ours = false;
      }
    },
    prepare: (sql) => apply(prepare, made, [sql]),
    exec: (sql) => c.mine(() => apply(exec, made, [sql])),
    // The same under the authorizer, for a migration's text.
    theirs: (sql) => apply(exec, made, [sql]),
    // Rows of the host's own query, each a list of its columns.
    ask: (sql, ...values) => c.mine(() => c.prepare(sql).all(...values)),
    // Another asked before each thing, from now on.
    guard: (next) => (asks = next),
    close: () => {
      if (made.isOpen) apply(close, made, []);
    },
  };
  try {
    // Older hosts take the options and ignore what they don't know, so each is looked for.
    const held = typeof setAuthorizer === "function" && typeof enableDefensive === "function" && made.limits !== undefined;
    if (!held) throw dbError("Unavailable", "this host's SQLite can't hold a program to its grant: Node 24.20 or later can");
    apply(enableDefensive, made, [true]);
    // Off already, by `allowExtension`. Deno has no such function.
    if (typeof enableLoadExtension === "function") apply(enableLoadExtension, made, [false]);
    // A view or an index of the file's own may call no function that isn't harmless.
    apply(exec, made, [`pragma trusted_schema = off; pragma query_only = ${reads ? "on" : "off"}`]);
    dbHeld(c, limits, keys);
    apply(setAuthorizer, made, [(does, a, b, base) => (ours || asks(does, a, b, base) ? DB_ALLOW : DB_DENY)]);
    // One that is there and does nothing would let everything by.
    let asked = true;
    try {
      c.prepare("pragma user_version");
      asked = false;
    } catch {}
    if (!asked) throw dbError("Unavailable", "this host's SQLite doesn't ask before it acts: Node 24.20 or later does");
    // Deno 2.9 gives a statement that failed as one with no rows, and a failure of `exec` with
    // no number. An answer cut short in silence is worse than none.
    for (const failing of [() => c.exec("nonsense"), () => c.mine(() => c.prepare("select abs(-9223372036854775807 - 1)").iterate().next())]) {
      let told = false;
      try {
        failing();
      } catch (e) {
        told = isInteger(e?.errcode);
      }
      if (!told) throw dbError("Unavailable", "this host's SQLite doesn't tell of every failure: Node 24.20 or later does");
    }
  } catch (e) {
    c.close();
    throw dbFailure(e);
  }
  return c;
};

// ---- What was applied ----

// SQLite's own, and those two. Nothing else is left out, whatever its name: a trigger called
// `_cairn_x` could write rows as well as any other.
const dbHidden = ([type, name, on]) => /^sqlite_/i.test(name) || (type === "table" && (name === "_cairn_migrations" || name === "_cairn_schema") && on === name);

// Migrations in the order of their numbers, which must be whole, from 1, and used once.
const dbInOrder = (list) => {
  const out = [...list].sort((a, b) => a.number - b.number);
  for (let i = 0; i < out.length; i++) {
    if (!isInteger(out[i].number) || out[i].number < 1) throw dbError("WrongSchema", "a migration has no number");
    if (i > 0 && out[i].number === out[i - 1].number) throw dbError("WrongSchema", `two migrations have the number ${out[i].number}`);
  }
  return out;
};

// The list the database keeps of what its migrations made: `[type, name, on, sql]` for each,
// as SQLite wrote it down. A file can hold anything, so it is read as anything.
const dbKept = (text) => {
  let list;
  try {
    list = dbParse(text);
  } catch {}
  const row = (r) => Array.isArray(r) && r.length === 4 && r.every((v) => typeof v === "string");
  if (!Array.isArray(list) || !list.every(row)) throw dbError("WrongSchema", "the list the database keeps of its tables was changed by hand");
  return list;
};
const dbThing = ([type, name]) => `${type} ${name}`;
// For a message. Someone else may have named it.
const dbShown = ([type, name]) => `${type} \`${name.slice(0, 80).replace(/[\p{C}\u2028\u2029\x60]/gu, "?")}\``;

const dbSchema = (c) => c.ask("select type, name, tbl_name, sql from sqlite_schema order by type, name");

// What the database holds: the migrations applied to it, the list kept of what they made, and
// what is there now. Read together, so that they agree.
const dbState = (c) => {
  const begun = !c.made.isTransaction;
  if (begun) c.exec("begin");
  try {
    const rows = dbSchema(c);
    const has = (name) => rows.some((r) => r[0] === "table" && r[1] === name);
    return {
      applied: has("_cairn_migrations")
        ? c.ask("select number, name, sha256 from _cairn_migrations order by number").map((r) => ({ number: Number(r[0]), name: r[1], sha256: r[2] }))
        : [],
      // Both are there, or neither is.
      made: has("_cairn_migrations") || has("_cairn_schema") ? dbKept(has("_cairn_schema") ? c.ask("select made from _cairn_schema")[0]?.[0] : undefined) : [],
      schema: rows.filter((r) => !dbHidden(r)),
    };
  } finally {
    if (begun) c.exec("rollback");
  }
};

// The migrations still to apply, or why they and the database can't both be right.
const dbPending = async (state, wanted) => {
  const wrong = (why) => dbError("WrongSchema", why);
  const { applied } = state;
  const known = new Map(wanted.map((m) => [m.number, m]));
  for (const a of applied) {
    const m = known.get(a.number);
    if (m === undefined) throw wrong(`the database has migration ${a.number}, which isn't among the project's: its file is missing, or the program is older than its database`);
    if (m.sha256 !== a.sha256) throw wrong(`migration ${a.number} was changed after it was applied: put it back, and make the change in a new one`);
  }
  const last = applied.length === 0 ? 0 : applied[applied.length - 1].number;
  const pending = wanted.slice(applied.length);
  for (const m of wanted) {
    if (m.number < last && !applied.some((a) => a.number === m.number)) throw wrong(`migration ${m.number} wasn't applied, and ${last}, which comes after it, was: give it the next number`);
  }
  // What the migrations made is there as they made it. A tool that copies the database, or
  // looks into it, adds tables and indexes of its own, which no program can name. But a
  // trigger does more than the statement that sets it off says, so there may be none.
  const { made, schema } = state;
  if (applied.length === 0 && schema.length > 0) throw wrong(`the database has a ${dbShown(schema[0])} already, which no migration made: is the file another program's?`);
  const now = new Map(schema.map((r) => [dbThing(r), r]));
  for (const r of made) {
    const there = now.get(dbThing(r));
    if (there === undefined || there[2] !== r[2] || there[3] !== r[3]) throw wrong(`the database's ${dbShown(r)} isn't as its migrations made it: it was ${there === undefined ? "taken away" : "changed"} by hand`);
  }
  const trigger = schema.find((r) => r[0] === "trigger");
  if (trigger !== undefined) throw wrong(`the database has a ${dbShown(trigger)}, which was added by hand: it would change rows that no statement of the program's names`);
  return pending;
};

// The class that opens a database, from what the host gave: the class, or the module it is in.
const dbClass = (given) => {
  const made = typeof given === "function" ? given : (given?.Database ?? given?.DatabaseSync);
  if (typeof made !== "function") throw dbError("Unavailable", "this host has no SQLite yet: Node 24.20 or later has");
  return made;
};
const dbDriver = async (open) => {
  try {
    return await open();
  } catch {
    return undefined;
  }
};

// @region db-test: how migrations are applied, by `cairn db migrate`, and for a test in a
// database of its own. No program's loader has it.
const dbMigrated = "create table if not exists _cairn_migrations (number integer primary key, name text not null, sha256 text not null, applied integer not null) strict; create table if not exists _cairn_schema (id integer primary key check (id = 1), made text not null) strict";

// Applies migrations inside a transaction the caller opened, each with its row, and keeps
// the hash of what they made. The caller rolls back if it throws.
const dbApply = async (c, pending, now) => {
  // What another tool added is still its own when these are done.
  const before = dbState(c);
  const made = new Set(before.made.map(dbThing));
  const others = new Set(before.schema.map(dbThing).filter((thing) => !made.has(thing)));
  c.exec(dbMigrated);
  for (const m of pending) {
    const failed = (why) => dbError("Failed", `migration ${m.number} can't be applied: ${why}`);
    c.exec("savepoint cairn_migration");
    try {
      c.theirs(m.text);
    } catch (e) {
      const why = dbFailure(e);
      if (why.name === "Busy" || why.name === "Unavailable") throw why;
      if (e?.errcode === 23) throw failed("it does something a migration may not (only tables, indexes and rows are its to change)");
      const said = { __proto__: null, Duplicate: `two rows have the same \`${why.message}\``, BrokenReference: "a row refers to one that isn't there" };
      throw failed(said[why.name] ?? (why.name === "CheckFailed" || why.name === "Failed" ? why.message : why.name));
    }
    if (!c.made.isTransaction) throw failed("it ended the transaction it ran in");
    c.ask("insert into _cairn_migrations (number, name, sha256, applied) values (?, ?, ?, ?)", BigInt(m.number), m.name, m.sha256, now());
    c.exec("release cairn_migration");
  }
  // References aren't checked while migrations run, so that a table can be made again under
  // its own name without its rows' children going with it. They are checked now.
  const [broken] = c.ask("select \"table\" from pragma_foreign_key_check limit 1");
  if (broken !== undefined) throw dbError("Failed", `the migrations leave a row of \`${broken[0]}\` that refers to one that isn't there`);
  const own = dbSchema(c).filter((r) => !dbHidden(r) && !others.has(dbThing(r)));
  if (own.some((r) => /^_cairn/i.test(r[1]))) throw dbError("Failed", "a migration may not make a table whose name starts with `_cairn`");
  c.ask("insert into _cairn_schema (id, made) values (1, ?) on conflict (id) do update set made = excluded.made", dbQuote(own));
};

// What a migration may do: make, change and drop tables and indexes, and move rows. SQLite
// works on its own list of tables while it does, and won't let a statement do so itself.
const DB_MIGRATES = new Set(Object.values(DB_DOES));
const dbMigrationGuard = (does, a, b) => {
  // `alter table ... add column` looks over the rows by this one, which only reads.
  if (does === 19 && a === "quick_check") return true;
  if (!DB_MIGRATES.has(does)) return false;
  if (does === DB_DOES.function) return b !== "load_extension";
  // For most the first name is the table's; for `alter table` and an index, the second.
  const second = does === DB_DOES.createIndex || does === DB_DOES.dropIndex || does === DB_DOES.alterTable;
  return !/^_cairn/i.test(a ?? "") && !(second && /^_cairn/i.test(b ?? ""));
};

// Each migration with the hash it is known by.
const dbFiles = async (migrations) => {
  if (!Array.isArray(migrations)) throw dbError("Unavailable", "the host gave no migrations");
  const out = [];
  for (const { number, name, text } of migrations) {
    if (typeof name !== "string" || typeof text !== "string") throw dbError("Unavailable", "the host gave a migration with no name or no text");
    // SQLite stops reading at one, so what comes after would never be applied.
    if (text.includes("\0")) throw dbError("Failed", `migration ${number} has a zero character in it`);
    out.push({ number, name, text, sha256: await dbHash(text.replaceAll("\r\n", "\n")) });
  }
  return dbInOrder(out);
};

// The files of each list, read and hashed once: every test is given the same list.
const dbTests = new WeakMap();
// A database in memory with a project's migrations applied, as the program under test has it.
// One connection does both, since a database in memory is gone with its connection, and only
// Node 24.16 and later can copy one. So what let the migrations in is taken away again: the
// program gets its own limits, reads only if it may only read, has its references checked,
// and has its own guard. A program with a file never has a migration's rights at all.
// For twelve tables, each with an index, this takes 1.5 ms a test.
const dbInMemory = async (Database, migrations, { reads, limits, guard, keys, now = () => 0n }) => {
  if (!dbTests.has(migrations)) dbTests.set(migrations, dbFiles(migrations));
  const files = await dbTests.get(migrations);
  const c = dbConnect(Database, ":memory:", { reads: false, limits: { attach: 0 }, guard: dbMigrationGuard, keys: false });
  try {
    // 100 MB of its pages. All of it is in memory, and a migration can write more than it reads.
    c.exec("pragma max_page_count = 25600");
    c.exec("begin");
    await dbApply(c, files, now);
    c.exec("commit");
    for (const name of Object.keys(limits)) c.made.limits[name] = limits[name];
    c.exec(`pragma query_only = ${reads ? "on" : "off"}`);
    c.exec(`pragma foreign_keys = ${keys ? "on" : "off"}`);
    dbHeld(c, limits, keys);
    c.guard(guard);
    return c;
  } catch (e) {
    c.close();
    throw dbFailure(e);
  }
};
// @end db-test

export { apply, isInteger, CorePromise, dbTimer, dbUntimer, dbNow, DB_ROWS, DB_BYTES, DB_WAIT, DB_LIMITS, DB_AGAIN, DB_FUNCTIONS, DB_DOES, dbError, dbRefused, dbSays, dbFailure, dbValues, dbWrite, dbBytes, dbSection, DB_NONE, dbPlace, dbPatient, dbConnect, dbState, dbPending, dbApply, dbMigrationGuard, dbFiles, dbClass, dbDriver, dbInMemory };
