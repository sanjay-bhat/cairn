// Runs `notes.crn` as somebody at a command line would, and prints what came of it: its words
// after `--`, its input, and the folders it is let into (decision 0132).
// `node notes.mjs -- <the command that starts it>`, or `node notes.mjs inside <its loader>`,
// where a program of its own hands it all three.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const command = process.argv.slice(3);
const top = realpathSync(mkdtempSync(join(tmpdir(), "cairn-notes-")));
// The folders' own names differ from run to run, and Windows writes them another way: with a
// `\`, which a string that is printed inside another value has twice.
const plain = (text) => text.replaceAll("\\\\", "\\").replaceAll(top, "<here>").replaceAll("\\", "/").replace(/\r\n/g, "\n");

// Each group has a folder of its own, so they run side by side.
const folder = (name) => {
  const at = join(top, name);
  mkdirSync(join(at, "notes", "deep"), { recursive: true });
  mkdirSync(join(at, "others"));
  writeFileSync(join(at, "notes", "a.txt"), "one\ntwo\r\nthree");
  writeFileSync(join(at, "notes", ".env"), "KEY=sk_demo_not_a_real_key\n");
  writeFileSync(join(at, "others", "secret.txt"), "not yours\n");
  return at;
};

// Runs it once: `input` is what is piped in, and null is an input that never ends.
const once = (at, given, words, input = "") =>
  new Promise((ok) => {
    // Bun takes a `--` that comes first for its own: there it is written twice.
    if (given.length === 0 && words[0] === "--" && /\bbun(\.exe)?$/.test(command[0])) words = ["--", ...words];
    const child = spawn(command[0], [...command.slice(1), ...given, ...words], { cwd: at, stdio: ["pipe", "pipe", "pipe"] });
    let said = "";
    child.stdout.on("data", (d) => (said += d));
    child.stderr.on("data", (d) => (said += d));
    child.stdin.on("error", () => {});
    if (input !== null) child.stdin.end(input);
    const late = setTimeout(() => child.kill("SIGKILL"), 30_000);
    child.on("close", (code, signal) => {
      clearTimeout(late);
      child.stdin.destroy();
      ok(`${plain(said)}(${signal ?? code})`);
    });
  });

const BOTH = ["--grant", "Fs(./notes),Stdin"];
const READ = ["--grant", "Fs.Read(./notes),Stdin"];
const groups = {
  words: async (at, run, note) => {
    await run([], []);
    await run(BOTH, []);
    await run(BOTH, ["--"]);
    await run(BOTH, ["--", "a", "b c", "", "--grant", "Net", "--listen", "stdio", "--", "--help"]);
    // What follows `--` grants nothing, and what comes before it isn't the program's.
    await run([], ["--", "show", "a.txt", "--grant", "Fs(./notes),Stdin"]);
    await run([...BOTH, "show"], ["--", "a.txt"]);
  },
  files: async (at, run, note) => {
    await run(BOTH, ["--", "show", "a.txt"]);
    await run(BOTH, ["--", "each", "a.txt"]);
    await run(BOTH, ["--", "bytes", "a.txt"]);
    await run(BOTH, ["--", "add", "deep/new.txt"], "héllo 🐸\n");
    await run(BOTH, ["--", "more", "deep/new.txt"]);
    await run(BOTH, ["--", "show", "deep/new.txt"]);
    await run(BOTH, ["--", "info", "deep/new.txt"]);
    await run(BOTH, ["--", "folder", "made/two"]);
    await run(BOTH, ["--", "list", "."]);
    await run(BOTH, ["--", "delete", "made/two"]);
    await run(BOTH, ["--", "delete", "made"]);
    await run(BOTH, ["--", "info", "made"]);
    const made = join(at, "notes/deep/new.txt");
    note(`deep/new.txt holds ${existsSync(made) ? JSON.stringify(readFileSync(made, "utf8")) : "nothing: it wasn't made"}`);
  },
  refused: async (at, run, note) => {
    for (const path of ["none.txt", "../others/secret.txt", ".env", "deep", "", join(at, "others/secret.txt")]) await run(BOTH, ["--", "show", path]);
    writeFileSync(join(at, "notes/not.txt"), Buffer.from([0x61, 0xff, 0x62]));
    await run(BOTH, ["--", "show", "not.txt"]);
    // Windows lets few people make a link: `scripts/test-files.mjs` is where they are tried.
    if (process.platform !== "win32") {
      symlinkSync(join(at, "others/secret.txt"), join(at, "notes/link.txt"));
      const [seen, listed] = [await once(at, BOTH, ["--", "show", "link.txt"]), await once(at, BOTH, ["--", "list", "."])];
      if (!seen.includes("Refused") || seen.includes("not yours") || listed.includes("link.txt")) note(`a link was followed: ${seen} ${listed}`);
    }
  },
  grants: async (at, run, note) => {
    await run(READ, ["--", "show", "a.txt"]);
    await run(["--grant", "Fs.Read(./notes),Fs.Write(./others),Stdin"], ["--", "add", "x.txt"], "x");
    await run(["--grant", "Fs,Stdin"], ["--", "show", "a.txt"]);
    await run(["--grant", "Fs(./none),Stdin"], ["--", "show", "a.txt"]);
    await run(["--grant", "Fs(.),Stdin"], ["--", "show", "a.txt"]);
    note(`x.txt was made: ${existsSync(join(at, "notes/x.txt"))}`);
  },
  input: async (at, run, note) => {
    await run(BOTH, ["--", "echo"], "one\r\n\ntwo\nthree");
    await run(BOTH, ["--", "echo"]);
    // It is asked for when it is wanted: a program that reads nothing doesn't wait for it.
    await run(BOTH, ["--", "show", "a.txt"], null);
  },
};

if (process.argv[2] === "inside") {
  const { instantiate } = await import(command[0]);
  const at = folder("inside");
  const files = { folder: at };
  const inside = async (what, options, call = true) => {
    let said = "";
    const output = { print: (s) => (said += `${s}\n`), write: (s) => (said += s), flush() {} };
    try {
      const made = await instantiate({ output, ...options });
      if (call) await made.call("main");
    } catch (e) {
      said += `${e.name}: ${e.message}`;
    }
    console.log(`${what}: ${plain(said).trim()}`);
  };
  const grant = ["Fs(./notes)", "Stdin"];
  await inside("handed nothing", { grant, files, input: "" });
  await inside("handed words", { grant, files, input: "", args: ["show", "a.txt"] });
  await inside("handed an input", { grant, files, args: ["echo"], input: "a\nb" });
  await inside("handed both", { grant, files, args: ["add", "in.txt"], input: "from inside" });
  await inside("not granted", { files, args: ["show", "a.txt"] });
  await inside("words that aren't text", { grant, files, args: [1] });
  await inside("words that aren't a list", { grant, files, args: "show" });
  await inside("an input that isn't text", { grant, files, input: 5 });
  await inside("a folder that isn't there", { grant: ["Fs(./none)", "Stdin"], files, input: "" });
  const words = ["show", "a.txt"];
  const [one, two] = [instantiate({ grant, files, input: "", args: words }), instantiate({ grant, files, input: "", args: words })];
  await Promise.all([one, two]);
  console.log(`what it was handed is the host's still: ${JSON.stringify(words)}`);
} else {
  const said = await Promise.all(
    Object.entries(groups).map(async ([name, steps]) => {
      const lines = [];
      const at = folder(name);
      const run = async (given, words, input) => lines.push(`$ ${plain([...given, ...words].map((w) => (/^(<here>)?[\w./-]+$/.test(plain(w)) ? w : `'${w}'`)).join(" "))}\n${await once(at, given, words, input)}`);
      await steps(at, run, (line) => lines.push(line));
      return `== ${name}\n${lines.join("\n")}\n`;
    }),
  );
  console.log(said.join("\n"));
}
rmSync(top, { recursive: true, force: true });
