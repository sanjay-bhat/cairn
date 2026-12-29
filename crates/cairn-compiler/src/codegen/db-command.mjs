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

const dbMigrate = async (asked) => {
  const { file, root, shown, folder, migrations, apply, json } = asked;
  const given = { file, root, migrations, open: dbOpen };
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
  try {
    const { name, bytes } = await backUp({ file, root, to, open: dbOpen });
    // As it was typed, with the copy's name after it where that is a folder; or beside the file.
    const beside = () => `${shown.slice(0, shown.lastIndexOf("/") + 1)}${name}`;
    const at = to === null ? beside() : to.split(/[/\\]/).at(-1) === name ? to : `${to.replace(/[/\\]+$/, "")}/${name}`;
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
const dbPlans = async ({ queries, migrations, reserved, json }) => {
  let c;
  try {
    const Database = dbClass(await dbDriver(dbOpen));
    c = await dbInMemory(Database, migrations, { reads: false, limits: { attach: 0 }, guard: () => false, keys: true });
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

    // What there is to say of a plan: `[{ kind, called, tables }]`.
    const found = ({ sql, does, looks }) => {
      const rows = plan(sql);
      const by = new Map(rows.map((r) => [r.id, r]));
      const of = (called) => looks.filter((l) => l.from.some(([n, t]) => low(n) === called && tables.has(low(t))));
      const own = (called) => [...new Set(of(called).flatMap((l) => l.from.filter(([n]) => low(n) === called).map(([, t]) => low(t))))];
      const sorts = rows.some((r) => r.detail === "USE TEMP B-TREE FOR ORDER BY");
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
        const key = r.parent === 0n && (does === "insert" ? of(called).length === 0 : does !== "select" && later);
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
          } else if (sorts && !/USING/.test(rest) && of(called).some((l) => l.limited && l.order.length > 0)) say("sort", mine);
        }
      }
      return out;
    };
    const same = (a, b) => a.kind === b.kind && a.called === b.called;

    const name = (n) => (reserved.includes(` ${low(n)} `) ? `"${n}"` : n);
    const index = (table, cols) => {
      const taken = (n) => c.ask("select 1 from sqlite_schema where lower(name) = lower(?)", n).length > 0;
      let own = `${tables.get(table)}_by_${cols.join("_")}`;
      for (let i = 2; taken(own); i++) own = `${tables.get(table)}_by_${cols.join("_")}_${i}`;
      return `create index ${own} on ${name(tables.get(table))} (${cols.map(name).join(", ")});`;
    };
    // The columns an index might be of, the likeliest first.
    const maybe = (looks, { kind, called, tables: of }) => {
      const all = [];
      for (const table of of) {
        if (kind === "key") {
          const keys = new Map();
          for (const [id, col] of c.ask('select id, "from" from pragma_foreign_key_list(?) order by id, seq', tables.get(table))) keys.set(id, [...(keys.get(id) ?? []), col]);
          for (const cols of keys.values()) all.push([table, cols]);
          continue;
        }
        const here = (list) => list.filter(([t, col]) => (t === null || low(t) === called) && columns.get(table).has(low(col))).map(([, col]) => col);
        for (const l of looks.filter((l) => l.from.some(([n, t]) => low(n) === called && low(t) === table))) {
          const [equal, range, order] = [here(l.equal), here(l.range), here(l.order)];
          for (const cols of [[...equal, ...range.slice(0, 1)], [...equal, ...order], equal, ...equal.map((x) => [x]), ...range.map((x) => [x]), order]) all.push([table, cols]);
        }
      }
      const seen = new Set();
      return all
        .map(([table, cols]) => [table, cols.filter((x, i) => cols.findIndex((y) => low(y) === low(x)) === i)])
        .filter(([table, cols]) => cols.length > 0 && cols.length <= 4 && !seen.has(`${table} ${low(cols.join())}`) && seen.add(`${table} ${low(cols.join())}`));
    };
    // The indexes with which it no longer does this, and does nothing of the kind instead.
    const ends = (q, wrong, before) => {
      const picked = [];
      let now = before;
      c.exec("savepoint cairn_tries");
      try {
        for (const [table, cols] of maybe(q.looks, wrong)) {
          const makes = index(table, cols);
          c.exec("savepoint cairn_try");
          c.exec(makes);
          const then = found(q);
          const better = then.length < now.length && then.every((f) => now.some((b) => same(b, f))) && then.filter((f) => same(f, wrong)).length < now.filter((f) => same(f, wrong)).length;
          if (!better) c.exec("rollback to cairn_try");
          c.exec("release cairn_try");
          if (!better) continue;
          picked.push(makes);
          now = then;
          if (!now.some((f) => same(f, wrong))) return picked;
        }
        return [];
      } finally {
        c.exec("rollback to cairn_tries; release cairn_tries");
      }
    };

    const warnings = [];
    let slow = 0;
    for (const q of queries) {
      const all = found(q);
      if (all.length > 0) slow++;
      for (const [i, f] of all.entries()) {
        if (all.findIndex((b) => same(b, f)) !== i) continue;
        const table = f.tables.length === 1 ? tables.get(f.tables[0]) : f.called;
        warnings.push({ kind: f.kind, table, sql: q.sql.replace(/\s+/g, " ").trim(), at: q.at.map(([file, line, column]) => ({ file, line, column })), indexes: ends(q, f, all) });
      }
    }
    if (json) {
      console.log(JSON.stringify({ queries: queries.length, warnings: warnings.map(({ kind, table, sql, at, indexes }) => ({ message: DB_SLOW[kind](table), table, sql, at, indexes })) }));
      return 0;
    }
    const lines = warnings.flatMap(({ kind, table, sql, at, indexes }) => [
      `warning: this query ${DB_SLOW[kind](table)}`,
      ...at.map(({ file, line, column }) => `  --> ${file}:${line}:${column}`),
      `   | ${plain(sql.length > 120 ? `${sql.slice(0, 117)}...` : sql)}`,
      `   = help: ${indexes.length > 0 ? `${indexes.map((i) => `\`${i}\``).join(" and ")} ${indexes.length > 1 ? "end" : "ends"} that` : "no index of the columns it names ends that"}`,
      "",
    ]);
    const count = queries.length === 1 ? "1 query" : `${queries.length} queries`;
    if (queries.length === 0) lines.push("The program asks its database nothing yet.");
    else if (slow === 0) lines.push(`${count}, and none reads a whole table to find a few rows.`);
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
    c?.close();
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
