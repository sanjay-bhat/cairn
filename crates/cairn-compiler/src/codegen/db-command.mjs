// `cairn db migrate` (decision 0113), for both commands. The native one and npm's hand Node
// one text on its standard input: `GIVEN`, then `db-sqlite.mjs`, the `db-migrate` part of
// `db.mjs`, and this (`db_command.rs`). So the two say and do the same, and nothing is written
// to do it.
//
// `GIVEN` is what was asked and what the compiler made of the project:
//   file, root      the database's file, and the project's folder it must be in
//   shown, folder   the file and the folder of migrations, as this command shows them
//   migrations      `[{ number, name, text, destroys, deletes, updates }]`, checked, in order
//   apply, json     the options
//   named           the project's folder as it was typed, or null if none was
//   needs           what to say of a Node too old
const dbMigrate = async ({ file, root, shown, folder, migrations, apply, json, named, needs }) => {
  // A comment names what a migration destroys, and could hold anything.
  const plain = (text) => text.replace(/[\u0000-\u001f\u007f-\u009f\u2028\u2029]/g, "?");
  // What follows a command to say the same project again. It is as it was typed, and someone
  // may paste it into a shell, so any but the plainest folder is quoted as shells there read
  // it. Windows has two, which agree on few signs; one they don't agree on isn't repeated.
  const again = () => {
    if (named === null) return "";
    const windows = process.platform === "win32";
    if (/^[\w./+=:-]+$/.test(named) || (windows && /^[\w./\\+=:-]+$/.test(named))) return ` ${named}`;
    if (/[\p{C}\u2028\u2029]/u.test(named) || (windows && !/^[\p{L}\p{M}\p{N} ./\\+=:_,;&@#()\[\]{}'-]+$/u.test(named))) return ' "the project\'s folder"';
    return windows ? ` "${named.replace(/[/\\]+$/, "")}"` : ` '${named.replaceAll("'", "'\\''")}'`;
  };
  const version = process.versions.node.split(".").map(Number);
  if (version[0] < 24 || (version[0] === 24 && version[1] < 15)) {
    console.error(`error: found Node.js v${process.versions.node}. ${needs}`);
    return 1;
  }
  const given = { file, root, migrations, open: () => import("node:sqlite") };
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
      const how = `\`cairn db migrate --apply${again()}\``;
      if (todo.length === 0) lines.push(`\`${shown}\` has every migration.`);
      else if (made) lines.push("Nothing was changed.", `help: ${how} copies \`${shown}\`, then applies what is pending: all of it, or nothing`);
      else lines.push("There is no database yet, and nothing was changed.", `help: ${how} makes it, in \`${shown}\``);
      console.log(lines.join("\n"));
    }
    return 0;
  } catch (e) {
    const why = dbFailure(e);
    const lines = [`error: ${why.name === "Busy" ? "another program held the database for 5 seconds, and this gave up" : plain(why.message)}`];
    const help = helps(why);
    if (help !== undefined) lines.push(`help: ${help}`);
    if (why.backup !== undefined) lines.push(`help: \`cairn db migrate${again()}\` says what was applied; the copy made first is \`${shown.slice(0, shown.lastIndexOf("/") + 1)}${why.backup}\``);
    else if (apply) lines.push("Nothing was applied: the database is as it was.");
    console.error(lines.join("\n"));
    return 1;
  }

  function none() {
    return `There are no migrations in \`${folder}\` yet. The first is a file such as \`${folder}/0001-notes.sql\`, with a \`create table\` in it.`;
  }
  // What to do about a failure whose message doesn't say.
  function helps({ name, message }) {
    if (name === "Busy") return "stop that program, then run this again";
    for (const [of, what] of [
      [/was changed after it was applied/, "where the project is in git, its log of that file shows what it was"],
      [/isn't among the project's/, `put its file back in \`${folder}\`, or run the version of the project that the database is for`],
      [/changed by hand/, "undo that change, or put back a copy from before it, then make the change in a migration"],
      [/last write to the database didn't finish/, `\`cairn db migrate --apply${again()}\` puts it right too`],
    ]) {
      if (of.test(message)) return what;
    }
    return name === "Unavailable" || name === "Refused" ? `the file is \`${shown}\`, which \`[database]\` in \`cairn.toml\` names` : undefined;
  }
};
process.exitCode = await dbMigrate(GIVEN);
