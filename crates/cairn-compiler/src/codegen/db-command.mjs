// `cairn db` (decisions 0113 and 0137), for both commands. The native one and npm's hand Node
// one text on its standard input: `GIVEN`, then `db-sqlite.mjs`, the `db-migrate` part of
// `db.mjs`, and this (`db_command.rs`). So the two say and do the same, and nothing is written
// to do it.
//
// `GIVEN` is what was asked and what the compiler made of the project:
//   does            `migrate`, `backup` or `plans`
//   file, root      the database's file, and the project's folder it must be in
//   shown, folder   the file and the folder of migrations, as this command shows them
//   migrations      `[{ number, name, text, destroys, deletes, updates }]`, checked, in order
//   apply, to, json the options
//   named           the project's folder as it was typed, or null if none was
//   needs           what to say of a Node too old
// and for `plans`, which opens no database of the project's, `migrations` with
//   queries         `[{ sql, does, looks, at }]`: `sql/looks.rs` says what `looks` holds, and
//                   `at` is each place it is written, `[file, line, column]`
//   reserved        the words a name in a migration is quoted for

// A comment names what a migration destroys, and could hold anything.
const plain = (text) => text.replace(/[\p{C}\u2028\u2029]/gu, "?");
const dbOpen = () => import("node:sqlite");

// What follows a command to say the same project again. It is as it was typed, and someone
// may paste it into a shell, so any but the plainest folder is quoted as shells there read
// it. Windows has two, which agree on few signs; one they don't agree on isn't repeated.
const dbAgain = ({ named }) => {
  if (named === null) return "";
  const windows = process.platform === "win32";
  if (/^[\w./+:-]+$/.test(named) || (windows && /^[\w./\\+:-]+$/.test(named))) return ` ${named}`;
  if (/[\p{C}\u2028\u2029]/u.test(named) || (windows && !/^[\p{L}\p{M}\p{N} ./\\+=:_,;&@#()\[\]{}'-]+$/u.test(named))) return ' "the project\'s folder"';
  return windows ? ` "${named.replace(/[/\\]+$/, "")}"` : ` '${named.replaceAll("'", "'\\''")}'`;
};

// The lines a failure is told in: what happened, and what to do where the message doesn't say.
const dbTold = (e, given) => {
  const { name, message } = dbFailure(e);
  const help = dbHelp({ name, message }, given);
  const why = name === "Busy" ? "another program held the database for 5 seconds, and this gave up" : plain(message);
  return [`error: ${why}`, ...(help === undefined ? [] : [`help: ${help}`])];
};
const dbHelp = ({ name, message }, given) => {
  if (name === "Busy") return "stop that program, then run this again";
  for (const [of, what] of [
    [/was changed after it was applied/, "where the project is in git, its log of that file shows what it was"],
    [/isn't among the project's/, `put its file back in \`${given.folder}\`, or run the version of the project that the database is for`],
    [/ by hand/, "undo that change, or put back a copy from before it, then make the change in a migration"],
    [/last write to the database didn't finish/, `\`cairn db migrate --apply${dbAgain(given)}\` puts it right too`],
  ]) {
    if (of.test(message)) return what;
  }
  // Said of the copy's place, and not of the database.
  if (given.does === "backup" && / copy|under that name/.test(message)) return undefined;
  return name === "Unavailable" || name === "Refused" ? `the file is \`${given.shown}\`, which \`[database]\` in \`cairn.toml\` names` : undefined;
};

// What a thread beside this one does, since nothing here can interrupt SQLite. It ends the
// process when the command that started it is gone, whose caller was told that it failed: a
// migration would be applied after that, or hold the database for as long as it runs. What it
// was making goes with it (`half`), but for the copy of a database that is being changed. And
// after `limit` milliseconds, if there is one, it says why, in `late`, by how many migrations
// were through. `bell` has that number, and which came first: that the change is being saved
// (1), or that this ends it (2). Its own text is run, so it can use nothing from outside.
const dbAttends = () => {
  const { workerData, parentPort, receiveMessageOnPort } = require("node:worker_threads");
  const { parent, limit, bell, late } = workerData;
  const { rmSync, writeSync } = require("node:fs");
  // Windows keeps the number of a parent that is gone.
  const gone = () => {
    if (process.ppid !== parent) return true;
    try {
      return !process.kill(parent, 0);
    } catch (e) {
      return e.code === "ESRCH";
    }
  };
  const began = performance.now();
  const still = new Int32Array(new SharedArrayBuffer(4));
  let half = null;
  parentPort.postMessage(0);
  for (;;) {
    for (let m; (m = receiveMessageOnPort(parentPort)) !== undefined; ) half = m.message;
    const over = limit !== null && performance.now() - began > limit;
    if (over || gone()) {
      try {
        if (over) writeSync(2, late[Atomics.load(bell, 0)] ?? late.at(-1));
        if (Atomics.compareExchange(bell, 1, 0, 2) === 1) half = null;
        for (const left of half === null ? [] : ["", "-journal", "-wal", "-shm"]) rmSync(`${half}${left}`, { force: true });
      } catch {}
      process.kill(process.pid, "SIGKILL");
    }
    Atomics.wait(still, 0, 0, 100);
  }
};
const dbAttended = async (limit = null, late = []) => {
  const { Worker } = await import("node:worker_threads");
  const bell = new Int32Array(new SharedArrayBuffer(8));
  const watcher = new Worker(`(${dbAttends})()`, { eval: true, env: {}, execArgv: [], workerData: { parent: process.ppid, limit, bell, late } });
  await new Promise((go) => watcher.once("message", go));
  // It is no reason to go on once the rest is done.
  watcher.unref();
  return {
    half: (file) => watcher.postMessage(file),
    next: () => Atomics.add(bell, 0, 1),
    // It has begun to end this one, and what was made is going.
    saving: () => void (Atomics.compareExchange(bell, 1, 0, 1) === 2 && Atomics.wait(bell, 1, 2)),
  };
};

const dbMigrate = async (asked) => {
  const { file, root, shown, folder, migrations, apply, json } = asked;
  const { half, saving } = await dbAttended();
  const given = { file, root, migrations, open: dbOpen, half, saving };
  const names = (list) => list.map(({ number, name }) => ({ number, name }));
  const about = (list) => migrations.filter((m) => list.some((other) => other.number === m.number));
  const row = (word, m) => `  ${word}  ${m.name}`;
  const loss = (m) =>
    [["destroys", m.destroys], ["deletes rows of", m.deletes], ["changes rows of", m.updates]].flatMap(([what, of]) => of.map((name) => `           ${what} \`${plain(name)}\``));
  try {
    if (apply) {
      const { applied, backup } = await migrate(given);
      // The copy is beside the file.
      const copy = backup === null ? null : `${shown.slice(0, shown.lastIndexOf("/") + 1)}${backup}`;
      if (json) console.log(JSON.stringify({ database: shown, made: migrations.length > 0, applied: names(migrations), pending: [], now: applied, backup: copy }));
      else if (migrations.length === 0) console.log(none());
      else {
        const did = about(applied).flatMap((m) => [row("applied", m), ...loss(m)]);
        const now = applied.length > 0 && copy === null ? `Made \`${shown}\`, with every migration.` : `\`${shown}\` has every migration.`;
        console.log([...did, ...(did.length > 0 ? [""] : []), now, ...(copy === null ? [] : [`As it was before, it is in \`${copy}\`.`])].join("\n"));
      }
      return 0;
    }
    const { made, applied, pending } = await plan(given);
    const [done, todo] = [migrations.slice(0, applied), about(pending)];
    if (json) {
      const each = todo.map(({ number, name, destroys, deletes, updates }) => ({ number, name, destroys, deletes, updates }));
      console.log(JSON.stringify({ database: shown, made, applied: names(done), pending: each }));
    } else if (migrations.length === 0) console.log(none());
    else {
      const lines = [...done.map((m) => row("applied", m)), ...todo.flatMap((m) => [row("pending", m), ...loss(m)]), ""];
      const how = `\`cairn db migrate --apply${dbAgain(asked)}\``;
      if (todo.length === 0) lines.push(`\`${shown}\` has every migration.`);
      else if (made) lines.push("Nothing was changed.", `help: ${how} copies \`${shown}\`, then applies what is pending: all of it, or nothing`);
      else lines.push("There is no database yet, and nothing was changed.", `help: ${how} makes it, in \`${shown}\``);
      console.log(lines.join("\n"));
    }
    return 0;
  } catch (e) {
    const why = dbFailure(e);
    const lines = dbTold(why, asked);
    if (why.backup !== undefined) lines.push(`help: \`cairn db migrate${dbAgain(asked)}\` says what was applied; the copy made first is \`${shown.slice(0, shown.lastIndexOf("/") + 1)}${why.backup}\``);
    else if (apply) lines.push("Nothing was applied: the database is as it was.");
    console.error(lines.join("\n"));
    return 1;
  }

  function none() {
    return `There are no migrations in \`${folder}\` yet. The first is a file such as \`${folder}/0001-notes.sql\`, with a \`create table\` in it.`;
  }
};

const dbBackup = async (asked) => {
  const { file, root, shown, to, json } = asked;
  let clear = () => {};
  let done = false;
  // Given up on, it leaves nothing: half a copy holds people's data, and nobody would look for
  // it. That is so too when the command that started this one is gone, whose caller was told
  // that it failed.
  const stop = (code) => {
    if (done) return;
    clear();
    console.error("Stopped. No copy was made.");
    process.exit(code);
  };
  for (const [signal, code] of [["SIGINT", 130], ["SIGTERM", 143], ["SIGHUP", 129]]) process.on(signal, () => stop(code));
  const parent = process.ppid;
  const gone = () => {
    if (process.ppid !== parent) return true;
    try {
      process.kill(parent, 0);
      return false;
    } catch (e) {
      return e.code === "ESRCH";
    }
  };
  const look = () => gone() && stop(1);
  setInterval(look, 100).unref();
  try {
    const { name, whole, within, moved, bytes } = await backUp({ file, root, to, open: dbOpen, making: (undo) => (clear = undo), naming: look });
    done = true;
    // As it was typed, with the copy's name after it where that is a folder; or beside the
    // file, which a link may have in another folder than the one shown.
    const beside = () => (moved ? whole : `${shown.slice(0, shown.lastIndexOf("/") + 1)}${name}`);
    const at = to === null ? beside() : within ? `${to.replace(/[/\\]+$/, "")}/${name}` : to;
    const size = bytes < 1_000_000 ? `${Math.ceil(bytes / 1000)} KB` : `${(bytes / 1_000_000).toFixed(1)} MB`;
    if (json) console.log(JSON.stringify({ database: shown, backup: at, bytes }));
    else console.log(`Copied \`${shown}\` to \`${plain(at)}\`: ${size}, and the copy holds together.`);
    return 0;
  } catch (e) {
    console.error([...dbTold(e, asked), "No copy was made."].join("\n"));
    return 1;
  }
};

// Which queries read a whole table to find a few rows. The tables are made in memory by the
// migrations, and SQLite is asked how it would run each query there: with nothing in a table,
// it plans as it does for a database that was never analysed, which is how a program's is.
// Its words for a plan are its own, and may change with a version, so this warns and never
// fails; and an index is only named once SQLite, with it there, no longer reads the table.
const DB_PLANS_MS = 60_000;
const dbPlans = async ({ queries, migrations, reserved, json }) => {
  const after = `${DB_PLANS_MS / 1000} seconds`;
  const { next } = await dbAttended(DB_PLANS_MS, [
    ...migrations.map((m) => `error: after ${after} \`${plain(m.name)}\` was still running, so this gave up\nhelp: the migrations are run here in memory, on tables with no rows but those they add: one that takes so long is more than a migration should do\n`),
    `error: after ${after} not every query had been looked at, so this gave up\n`,
  ]);
  let c;
  let keyed;
  let bare;
  try {
    const Database = dbClass(await dbDriver(dbOpen));
    const made = (keys) => dbInMemory(Database, migrations, { reads: false, limits: { attach: 0 }, guard: () => false, keys, now: () => (keys && next(), 0n) });
    // The first time around counts the migrations.
    c = keyed = await made(true);
    // The plan of an `insert` has all of each table that points at the one it adds to, and
    // SQLite reads that only while a row points at one that isn't there. So the tables an
    // `insert` is asked about have no such rules.
    if (queries.some((q) => q.does === "insert")) bare = await made(false);
    // What it does, in its order, and what each is a part of.
    const plan = (sql) => c.ask(`explain query plan ${sql}`).map(([id, parent, , detail]) => ({ id, parent, detail: String(detail) }));
    const words = (sql, shape) => plan(sql).some((r) => shape.test(r.detail));
    if (!words("select sha256 from _cairn_migrations where name = 'a'", /^SCAN _cairn_migrations$/) || !words("select name from _cairn_migrations where number = 1", /^SEARCH _cairn_migrations USING INTEGER PRIMARY KEY/)) {
      throw dbError("Unavailable", "this host's SQLite says how it runs a query in words this doesn't know, so nothing can be told of them");
    }
    const low = (s) => s.toLowerCase();
    const tables = new Map(c.ask("select name from sqlite_schema where type = 'table'").map(([name]) => [low(name), name]));
    const columns = new Map();
    for (const [key, name] of tables) columns.set(key, new Set(c.ask("select name from pragma_table_info(?)", name).map(([n]) => low(n))));
    // The column that is a row's own number, which every index of its table ends with anyway.
    const number = new Map();
    for (const [key, name] of tables) {
      const own = c.ask("select name, type from pragma_table_info(?) where pk > 0", name);
      if (own.length === 1 && low(own[0][1]) === "integer") number.set(key, low(own[0][0]));
    }

    // What there is to say of a plan: `[{ kind, called, tables }]`.
    const found = ({ sql, does, looks }) => {
      const rows = plan(sql);
      const by = new Map(rows.map((r) => [r.id, r]));
      const of = (called) => looks.filter((l) => l.from.some(([n, t]) => low(n) === called && tables.has(low(t))));
      const own = (called) => [...new Set(of(called).flatMap((l) => l.from.filter(([n]) => low(n) === called).map(([, t]) => low(t))))];
      // Which parts of the plan sort all that they read, whatever they read it by.
      const sorts = new Set(rows.filter((r) => r.detail === "USE TEMP B-TREE FOR ORDER BY").map((r) => r.parent));
      const out = [];
      // How many parts of the statement with a `where` read a table by this name.
      const left = new Map();
      const looped = new Set();
      for (const r of rows) {
        const m = /^(SCAN|SEARCH) (\w+)(.*)$/s.exec(r.detail);
        if (m === null) {
          if (/^MULTI-INDEX OR/.test(r.detail)) looped.add(r.parent);
          continue;
        }
        const [, how, name, rest] = m;
        const called = low(name);
        const later = looped.has(r.parent);
        looped.add(r.parent);
        const say = (kind, of) => out.push({ kind, called, tables: of });
        // What a changed row makes SQLite look for in other tables, for their foreign keys.
        const key = r.parent === 0n && does !== "select" && does !== "insert" && later;
        if (key) {
          if (how === "SCAN" && tables.has(called)) say("key", [called]);
          continue;
        }
        const mine = own(called);
        if (mine.length === 0) continue;
        if (how === "SEARCH") {
          if (/^( EXISTS)? USING AUTOMATIC /.test(rest)) say("made", mine);
          else if (rest === "") say("end", mine);
          continue;
        }
        let around = by.get(r.parent);
        while (around !== undefined && !around.detail.startsWith("CORRELATED")) around = by.get(around.parent);
        if (later) say("join", mine);
        else if (around !== undefined) say("each", mine);
        else {
          const n = left.get(called) ?? of(called).filter((l) => l.filtered).length;
          if (n > 0) {
            left.set(called, n - 1);
            say("where", mine);
          } else if (sorts.has(r.parent) && of(called).some((l) => l.limited && l.sorted)) say("sort", mine);
        }
      }
      return out;
    };
    const same = (a, b) => a.kind === b.kind && a.called === b.called;
    // How many tables or their indexes it reads from end to end, whatever for.
    const whole = ({ sql }) => plan(sql).filter((r) => /^SCAN \w+/.test(r.detail) && !/ VIRTUAL TABLE /.test(r.detail)).length;

    const name = (n) => (reserved.includes(` ${low(n)} `) ? `"${n}"` : n);
    const index = (table, cols) => {
      const taken = (n) => c.ask("select 1 from sqlite_schema where lower(name) = lower(?)", n).length > 0;
      let own = `${tables.get(table)}_by_${cols.join("_")}`;
      for (let i = 2; taken(own); i++) own = `${tables.get(table)}_by_${cols.join("_")}_${i}`;
      return `create index ${own} on ${name(tables.get(table))} (${cols.map(name).join(", ")});`;
    };
    // The indexes to try, one at a time and then a few at once, the likeliest first.
    const tries = (looks, { kind, called, tables: of }) => {
      const one = [];
      const sides = [];
      if (kind === "key") {
        for (const table of of) {
          const keys = new Map();
          for (const [id, col] of c.ask('select id, "from" from pragma_foreign_key_list(?) order by id, seq', tables.get(table))) keys.set(id, [...(keys.get(id) ?? []), col]);
          for (const cols of keys.values()) one.push([table, cols]);
        }
      } else {
        const parts = looks.filter((l) => l.from.some(([n, t]) => low(n) === called && of.includes(low(t))));
        // Its own columns, then those of what it is read with: with an index there, SQLite may
        // begin at that table instead.
        for (const own of [true, false]) {
          for (const l of parts) {
            for (const [n, t] of l.from) {
              const table = low(t);
              if ((low(n) === called) !== own || !tables.has(table)) continue;
              const here = (list) => list.filter(([q, col]) => (q === null || low(q) === low(n)) && columns.get(table).has(low(col))).map(([, col]) => col);
              const [equal, range, either, order] = [here(l.equal), here(l.range), here(l.either), here(l.order)];
              const first = (l.limited || kind === "end") && order.length > 0 ? [[...equal, ...order]] : [];
              for (const cols of [...first, [...equal, ...range.slice(0, 1)], [...equal, ...order], equal, ...[...equal, ...range, ...either].map((x) => [x]), order]) one.push([table, cols]);
              // Each side of an `or` is found by an index of its own.
              const each = [...new Set(either.map(low))].filter((x) => x !== number.get(table));
              if (each.length > 1 && each.length <= 4) sides.push(each.map((x) => [table, [either.find((y) => low(y) === x)]]));
            }
          }
        }
      }
      const seen = new Set();
      const alone = one
        .map(([table, cols]) => [table, cols.filter((x, i) => low(x) !== number.get(table) && cols.findIndex((y) => low(y) === low(x)) === i)])
        .filter(([table, cols]) => cols.length > 0 && cols.length <= 4 && !seen.has(`${table} ${low(cols.join())}`) && seen.add(`${table} ${low(cols.join())}`));
      const pairs = alone.flatMap((a, i) => alone.slice(i + 1).filter((b) => b[0] !== a[0]).map((b) => [a, b]));
      return [...alone.map((a) => [a]), ...sides, ...pairs.slice(0, 60)];
    };
    // The indexes with which it no longer does this, and does nothing of the kind instead.
    const ends = (q, wrong, before) => {
      const is = (f) => same(f, wrong);
      const picked = [];
      let now = before;
      let read = whole(q);
      // Sorted by an index, it is still a read of the whole, and it stops early.
      const fewer = !["sort", "made", "end"].includes(wrong.kind);
      c.exec("savepoint cairn_tries");
      try {
        for (const set of tries(q.looks, wrong)) {
          c.exec("savepoint cairn_try");
          const makes = [];
          for (const [table, cols] of set) {
            makes.push(index(table, cols));
            c.exec(makes.at(-1));
          }
          const then = found(q);
          const reads = whole(q);
          // An index on one table can make SQLite read all of another, which is no better.
          const better = then.length < now.length && then.every((f) => now.some((b) => same(b, f))) && then.filter(is).length < now.filter(is).length && (fewer ? reads < read : reads <= read);
          if (!better) c.exec("rollback to cairn_try");
          c.exec("release cairn_try");
          if (!better) continue;
          picked.push(...makes);
          now = then;
          read = reads;
          if (!now.some(is)) break;
        }
        if (now.some(is)) return [];
        // Of several, one may have been there for nothing: without it, nothing comes back.
        return picked.filter((makes) => {
          if (picked.length === 1) return true;
          c.exec(`drop index ${/^create index (\w+)/.exec(makes)[1]}`);
          const without = found(q);
          if (without.every((f) => now.some((b) => same(b, f))) && without.length <= now.length && whole(q) <= read) return false;
          c.exec(makes);
          return true;
        });
      } finally {
        c.exec("rollback to cairn_tries; release cairn_tries");
      }
    };

    const warnings = [];
    let slow = 0;
    for (const q of queries) {
      c = q.does === "insert" ? bare : keyed;
      const all = found(q);
      if (all.length > 0) slow++;
      for (const [i, f] of all.entries()) {
        if (all.findIndex((b) => same(b, f)) !== i) continue;
        const table = f.tables.length === 1 ? tables.get(f.tables[0]) : f.called;
        warnings.push({ kind: f.kind, table, sql: q.sql.replace(/\s+/g, " ").trim(), at: q.at.map(([file, line, column]) => ({ file, line, column })), indexes: ends(q, f, all) });
      }
    }
    if (json) {
      console.log(JSON.stringify({ queries: queries.length, warnings: warnings.length, slow: warnings.map(({ kind, table, sql, at, indexes }) => ({ message: DB_SLOW[kind](table), table, sql, places: at, indexes })) }));
      return 0;
    }
    const lines = warnings.flatMap(({ kind, table, sql, at, indexes }) => [
      `warning: this query ${DB_SLOW[kind](table)}`,
      ...at.map(({ file, line, column }) => `  --> ${plain(file)}:${line}:${column}`),
      `   | ${plain(sql.length > 120 ? `${sql.slice(0, 117)}...` : sql)}`,
      `   = help: ${indexes.length > 0 ? `${indexes.map((i) => `\`${i}\``).join(" and ")} ${indexes.length > 1 ? "end" : "ends"} that` : "no index that this tried ends that"}`,
      "",
    ]);
    const count = queries.length === 1 ? "1 query" : `${queries.length} queries`;
    if (queries.length === 0) lines.push("The program asks its database nothing yet.");
    else if (slow === 0) lines.push(`${count}, and this found none that reads a whole table to find a few rows.`);
    else {
      lines.push(`${count}, and ${queries.length === 1 ? "it does" : `${slow} ${slow === 1 ? "does" : "do"}`} more work the more rows there are. That is fine while a table is small.`);
      if (warnings.some((w) => w.indexes.length > 0)) lines.push("An index goes in a new migration, and each makes saving to its table a little slower.");
    }
    console.log(lines.join("\n"));
    return 0;
  } catch (e) {
    const { message } = dbFailure(e);
    console.error(`error: ${plain(message)}`);
    return 1;
  } finally {
    keyed?.close();
    bare?.close();
  }
};
const DB_SLOW = {
  where: (t) => `reads all of \`${t}\` to find what its \`where\` asks for`,
  join: (t) => `reads all of \`${t}\` again for each row it is joined to`,
  each: (t) => `reads all of \`${t}\` again for each row of the query around it`,
  made: (t) => `makes an index of \`${t}\` each time it runs, and throws it away`,
  end: (t) => `reads all of \`${t}\` to find its greatest or its least`,
  sort: (t) => `reads and sorts all of \`${t}\` to give the first few`,
  key: (t) => `reads all of \`${t}\` to find the rows there that point at what it changes`,
};

const dbCommand = async (asked) => {
  const version = process.versions.node.split(".").map(Number);
  if (version[0] < 24 || (version[0] === 24 && version[1] < 20)) {
    console.error(`error: found Node.js v${process.versions.node}. ${asked.needs}`);
    return 1;
  }
  return { migrate: dbMigrate, backup: dbBackup, plans: dbPlans }[asked.does](asked);
};
process.exitCode = await dbCommand(GIVEN);
