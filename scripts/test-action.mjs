// Tests the GitHub Action's reports (action/cairn-action.mjs) with no GitHub: the
// annotations made from `cairn check --format json`, the summary made from two
// `cairn check --emit reach` reports, and the scores from two of `cairn eval --format json`.
// With `--cairn <path>`, also what a pull request can do to the step that runs its evals. Run
// by scripts/check.sh and CI.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

// The script is a command as well, which reads what it was started with.
const [, given] = process.argv.splice(2);
const { annotations, code, escapeData, escapeProperty, evals, summary } = await import("../action/cairn-action.mjs");

// Workflow commands: a message can't end the command early or forge another one.
assert.equal(escapeData("50%\nnext"), "50%25%0Anext");
assert.equal(escapeProperty("a:b,c"), "a%3Ab%2Cc");

const check = {
  diagnostics: [
    {
      code: "C0204",
      severity: "error",
      message: "can't add `string` and `int`",
      file: "src/a,b.crn",
      span: { line: 3, column: 5, endLine: 3, endColumn: 9 },
      notes: ["convert one side"],
      fixes: [{ message: "write `n.ToString()`", certain: true, edits: [] }],
    },
    {
      code: "C0253",
      severity: "warning",
      message: "`Total` is deprecated\n::error::forged",
      file: "src/main.crn",
      span: { line: 1, column: 1, endLine: 1, endColumn: 6 },
      fixes: [{ message: "use `Paid`", certain: false, edits: [] }],
    },
  ],
};
const { lines, errors } = annotations(check);
assert.equal(errors, 1);
assert.equal(lines.length, 2);
assert.equal(
  lines[0],
  "::error file=src/a%2Cb.crn,line=3,col=5,endLine=3,endColumn=9,title=Cairn C0204::can't add `string` and `int`%0Anote%3A convert one side%0Afix (certain%3A cairn fix applies it)%3A write `n.ToString()`".replace(/%3A/g, ":"),
);
assert.ok(lines[1].startsWith("::warning file=src/main.crn,"), lines[1]);
assert.ok(!lines[1].includes("\n") && lines[1].includes("%0A::error::forged"), lines[1]);
assert.ok(lines[1].endsWith("fix (a guess): use `Paid`"), lines[1]);

// A check that didn't run is never a pass: no report, or an exit code that isn't 0 or 1.
assert.equal(annotations({}, 1).failed, true);
assert.equal(annotations({ diagnostics: [] }, 2).failed, true);
assert.equal(annotations({ diagnostics: [] }, 1).errors, 0);
assert.ok(annotations({}, 101).lines[0].startsWith("::error title=Cairn::cairn check didn't run (exit code 101, no report)"));

// Code from a pull request can't break out of its backticks or run on.
assert.equal(code("a`b\nc"), "a b c");
assert.equal(code("x".repeat(150)).length, 100);

const base = {
  capabilities: {
    Net: [{ name: "Load", file: "src/catalog.crn", line: 3, reachedFrom: ["the program"] }],
    Fs: [{ name: "Save", file: "src/save.crn", line: 1, reachedFrom: [] }],
  },
  sites: [
    { kind: "[]", file: "src/main.crn", line: 4, code: "Console.Print(films[0]);" },
    { kind: "Unwrap", file: "src/main.crn", line: 9, code: "let n = one.Unwrap();" },
  ],
  holes: [],
  interface: "namespace Acme\n\npublic List<string> Load() uses Net;\npublic record Client(string Base) {\n    public string Get(string path);\n}\n",
};
const head = {
  capabilities: {
    Net: [
      { name: "Load", file: "src/catalog.crn", line: 5, reachedFrom: ["the program"] },
      { name: "Fetch", file: "src/net.crn", line: 2, reachedFrom: ["the program", 'test "loads"'] },
    ],
    Llm: [{ name: "Ask", file: "src/ai.crn", line: 1, reachedFrom: [] }],
  },
  // The same `[]` moved two lines down isn't new; a second `Unwrap` of the same text is.
  sites: [
    { kind: "[]", file: "src/main.crn", line: 6, code: "Console.Print(films[0]);" },
    { kind: "Unwrap", file: "src/main.crn", line: 11, code: "let n = one.Unwrap();" },
    { kind: "Unwrap", file: "src/main.crn", line: 12, code: "let n = one.Unwrap();" },
    { kind: "panic", file: "src/main.crn", line: 14, code: "panic(\"`boom`\");" },
  ],
  holes: [{ file: "src/ai.crn", line: 2, code: "let reply: string = todo();" }],
  interface: "namespace Acme\n\npublic List<string> Load() uses Net;\npublic record Client(string Base) {\n    public string Get(string path) uses Net;\n}\npublic string Fetch(string url) uses Net;\n",
};
const md = summary("examples/12-shop", base, head, check);
assert.ok(md.startsWith("### Cairn: `examples/12-shop`\n"), md);
assert.ok(md.includes("**Check:** 1 error, 1 warning, each on the diff with its fix."), md);
assert.ok(md.includes("- **Net**, now also needed by `Fetch` (`src/net.crn:2`), reached from `the program`, `test \"loads\"`"), md);
assert.ok(!md.includes("needed by `Load`"), md);
assert.ok(md.includes("- **Llm**, new: needed by `Ask` (`src/ai.crn:1`), reached from nothing yet"), md);
assert.ok(md.includes("- **Fs** is no longer needed"), md);
assert.ok(md.includes("```diff\n-     public string Get(string path);\n+     public string Get(string path) uses Net;\n+ public string Fetch(string url) uses Net;\n```"), md);
assert.ok(md.includes("2 new (`Unwrap` +1, `panic` +1), 0 gone."), md);
assert.ok(md.includes("- `src/main.crn:14`: `panic(\" boom \");`"), md);
assert.ok(md.includes("**Holes left** (`todo()`): 1 new."), md);

// A hostile file name stays text: inside a code span, with no backtick to close it early.
const hostile = { ...head, capabilities: { Net: [{ name: "F", file: "src/@sanjay <b>[click](https:evil.example) `x`.crn", line: 1, reachedFrom: ["@someone [a](b)"] }] } };
const evil = summary(".", base, hostile, { diagnostics: [] });
for (const line of evil.split("\n").filter((l) => l.includes("evil.example") || l.includes("@someone"))) {
  const outside = line.split("`").filter((_, i) => i % 2 === 0).join("");
  assert.ok(!/@|<b>|\]\(/.test(outside), `outside a code span: ${line}`);
}

// Nothing changed: said so in one line.
const same = summary(".", head, head, { diagnostics: [] });
assert.ok(same.includes("No change to what the code may do, what its npm packages bring, its interface, the places that can stop it, its holes, what it logs, what crosses its edge, or what its public code rests on."), same);
assert.ok(same.includes("**Check:** 0 errors, 0 warnings."), same);
// A base with no report (the path is new in this pull request) counts everything as new.
assert.ok(summary(".", {}, head, { diagnostics: [] }).includes("**Net**, new: needed by `Load`"));

// A new JavaScript module, or a new version of one, is shown: it can do whatever the host can
// (decision 0068). One whose pin is unchanged isn't.
const pinnedBase = { ...head, modules: [{ name: "burst", npm: "fake-burst", version: "1.2.3" }] };
const pinnedHead = { ...head, modules: [{ name: "burst", npm: "fake-burst", version: "1.2.4" }, { name: "shapes", file: "./js/shapes.mjs" }, { name: "x", npm: "@evil/x`y", version: "1.0.0" }] };
const mods = summary(".", pinnedBase, pinnedHead, { diagnostics: [] });
assert.ok(mods.includes("**New JavaScript modules** (each can do whatever the host can):"), mods);
assert.ok(mods.includes("- `burst`: the npm package `fake-burst@1.2.4`"), mods);
assert.ok(mods.includes("- `shapes`: the file `./js/shapes.mjs`"), mods);
assert.ok(!summary(".", pinnedBase, pinnedBase, { diagnostics: [] }).includes("New JavaScript modules"));
// Cairn packages: which came, which moved, and what one may do now that it didn't.
const use = (name, version, uses = [], more = {}) => ({ name, version, folder: `.cairn/packages/${name}@${version}`, direct: true, uses, modules: [], asks: [], ...more });
const usedBase = { ...head, packages: [use("slugs", "1.0.0"), use("pay", "1.0.0", ["Net(a.example)"]), use("old", "1.0.0")] };
const usedHead = { ...head, packages: [use("slugs", "1.1.0"), use("pay", "1.0.0", ["Net(a.example)", "Env(KEY)"]), use("new", "2.0.0", [], { direct: false }), use("mine", null, ["Clock"], { folder: "../mi`ne", modules: ["./js/a.mjs"] })] };
const used = summary(".", usedBase, usedHead, { diagnostics: [] });
for (const line of ["- `slugs@1.0.0` is now `slugs@1.1.0`\n", "- `pay@1.0.0`, **now also allowed** `Env(KEY)`\n", "- new: `new@2.0.0`, which another package uses, allowed nothing\n", "- new: `mine` in `../mi ne`, allowed `Clock`, `./js/a.mjs`\n", "- gone: `old@1.0.0`\n"]) assert.ok(used.includes(line), `${line}\n${used}`);
assert.ok(!summary(".", usedHead, usedHead, { diagnostics: [] }).includes("**Packages**"));
for (const line of mods.split("\n").filter((l) => l.includes("@evil"))) {
  const outside = line.split("`").filter((_, i) => i % 2 === 0).join("");
  assert.ok(!/@/.test(outside), `outside a code span: ${line}`);
}

// What the program logs and what crosses its edge (decision 0087): an event that moved isn't
// new; a changed template or attribute is; a new request out, server or binding is shown.
const event = (line, e, attrs) => ({ level: "INFO", event: e, attributes: attrs, logger: "Acme", file: "src/a.crn", line });
const logsBase = { ...head, logs: [event(3, "charging {cents}", [{ name: "cents", type: "int" }]), event(5, "done", [])], wire: { out: [], serves: [], externs: [] } };
const logsHead = {
  ...head,
  logs: [
    { with: true, attributes: [{ name: "order.id", type: "string" }], logger: "Acme", file: "src/a.crn", line: 2 },
    event(4, "charging {cents}", [{ name: "cents", type: "int" }]),
    event(6, "done {order.id}", [{ name: "order.id", type: "string" }]),
  ],
  wire: {
    out: [{ call: "Http.Get", to: '$"https://api.example/{id}"', file: "src/a.crn", line: 8, in: "Load", reads: ["Repo"], writes: [], reachedFrom: ["the program"] }],
    serves: [{ handler: "Handle", file: "src/main.crn", line: 3, reads: ["Order"], writes: ["Receipt"], reachedFrom: ["the program"] }],
    externs: [{ name: "Burst", module: "burst", js: "burst", async: false, params: ["int"], returns: "void", file: "src/fx.crn", line: 2, reachedFrom: [] }],
  },
};
const edge = summary(".", logsBase, logsHead, { diagnostics: [] });
assert.ok(edge.includes("**What the program logs**: 2 new or changed, 1 gone."), edge);
assert.ok(edge.includes("- `Log.With` of `order.id: string` (`src/a.crn:2`)"), edge);
assert.ok(edge.includes("- INFO `done {order.id}` with `order.id: string` (`src/a.crn:6`)"), edge);
assert.ok(edge.includes("- gone: INFO `done` (`src/a.crn:5`)"), edge);
assert.ok(!edge.includes("charging"), edge);
assert.ok(edge.includes("- a request out: `Http.Get` to `$\"https://api.example/{id}\"` in `Load` (`src/a.crn:8`), reading `Repo`"), edge);
assert.ok(edge.includes("- served by `Handle` (`src/main.crn:3`), taking `Order`, answering `Receipt`"), edge);
assert.ok(edge.includes("- a binding: `Burst(int)` gives `void`, from `burst`'s `burst` (`src/fx.crn:2`)"), edge);
// The same binding pointed at another JavaScript function is a change (the second review
// found `js` dropped from what `--emit wire` wrote, so this went unreported).
const repointed = { ...logsHead, wire: { ...logsHead.wire, externs: [{ ...logsHead.wire.externs[0], js: "deleteEverything" }] } };
assert.ok(summary(".", logsHead, repointed, { diagnostics: [] }).includes("from `burst`'s `deleteEverything`"));
assert.ok(!summary(".", logsHead, logsHead, { diagnostics: [] }).includes("crosses the program's edge** ("));

// The ledger (decision 0074, J-3): a public declaration that newly rests on something is
// shown; one that already did isn't.
const rest = (name, kind, inside, tool = false) => ({ name, tool, file: "src/a.crn", line: 4, restsOn: [{ kind, in: inside, file: "src/b.crn", line: 9 }] });
const ledgerBase = { ...head, restsOn: [rest("First", "Unwrap", "First")] };
const ledgerHead = { ...head, restsOn: [rest("First", "Unwrap", "First"), rest("Total", "todo", "Price"), rest("Refund", "panic", "Check", true)] };
const rests = summary(".", ledgerBase, ledgerHead, { diagnostics: [] });
assert.ok(rests.includes("**What public code rests on** (itself or through what it calls):"), rests);
assert.ok(rests.includes("- `Total` (`src/a.crn:4`) now rests on unfinished code (`todo()`) in `Price` (`src/b.crn:9`)"), rests);
assert.ok(rests.includes("- the tool `Refund` (`src/a.crn:4`) now rests on a `panic` in `Check` (`src/b.crn:9`)"), rests);
assert.ok(!rests.includes("`First`"), rests);

// A capability named as something `Object.prototype` has is a capability like any other
// (milestone 7's review: the summary threw on `constructor`).
const odd = JSON.parse('{"capabilities":{"constructor":[{"name":"F","file":"a.crn","line":1,"reachedFrom":[]}],"__proto__":[{"name":"G","file":"a.crn","line":2,"reachedFrom":[]}]}}');
const named = summary(".", {}, odd, { diagnostics: [] });
assert.ok(named.includes("**constructor**, new: needed by `F`") && named.includes("**__proto__**, new: needed by `G`"), named);

// What the pinned npm packages bring: a dependency added, gone, at another version, or at the
// same version with another hash, which a rewritten lock would show (decision 0086).
const dep = (name, version, integrity, pinned = false) => ({ name, version, integrity, pin: "burst", pinned });
const npmBase = { ...head, npm: [dep("fake-burst", "1.2.3", "sha512-A", true), dep("helper", "1.0.0", "sha512-H"), dep("old", "2.0.0", "sha512-O"), dep("util", "1.0.0", "sha512-U")] };
const npmHead = { ...head, npm: [dep("fake-burst", "1.2.3", "sha512-A", true), dep("helper", "1.0.0", "sha512-EVIL"), dep("util", "1.1.0", "sha512-U2"), dep("added", "0.1.0", "sha512-N")] };
const trees = summary(".", npmBase, npmHead, { diagnostics: [] });
assert.ok(trees.includes("**What the pinned npm packages bring**"), trees);
assert.ok(trees.includes("- `helper@1.0.0`, needed by `burst`: **its hash changed** with its version the same: `sha512-H` to `sha512-EVIL`"), trees);
assert.ok(trees.includes("- `util@1.0.0` is now `util@1.1.0`, needed by `burst`"), trees);
assert.ok(trees.includes("- new: `added@0.1.0`, needed by `burst`") && trees.includes("- gone: `old@2.0.0`, needed by `burst`"), trees);
assert.ok(!trees.includes("fake-burst"), trees);

// Which release the Action installs (action/install.sh, decision 0107): the one it is
// pinned to, by tag or by commit, unless `version` says otherwise. `gh` is a stand-in that
// knows two releases and writes down what it was asked.
if (process.platform !== "win32") {
  const work = mkdtempSync(join(tmpdir(), "cairn-action-"));
  try {
    const sha = "1d2692d7".padEnd(40, "0");
    writeFileSync(
      join(work, "gh"),
      `#!/usr/bin/env bash
echo "$*" >> "$RUNNER_TEMP/asked"
case "$1 $2" in
  "release view") echo v0.0.99 ;;
  "api --paginate") case "$*" in *'"${sha}"'*) echo v0.0.65 ;; esac ;;
  "release download")
    tag=$3; dir="\${!#}"; [ "$dir" = --clobber ] && dir="$RUNNER_TEMP/cairn-download"
    at="cairn-$tag-linux-x64"; mkdir -p "$RUNNER_TEMP/$at"
    printf '#!/bin/sh\\necho "cairn %s"\\n' "$tag" > "$RUNNER_TEMP/$at/cairn"; chmod +x "$RUNNER_TEMP/$at/cairn"
    tar czf "$dir/$at.tar.gz" -C "$RUNNER_TEMP" "$at"
    cd "$dir"; if command -v sha256sum > /dev/null; then sha256sum "$at.tar.gz"; else shasum -a 256 "$at.tar.gz"; fi > SHA256SUMS ;;
  *) exit 9 ;;
esac
`,
    );
    chmodSync(join(work, "gh"), 0o755);
    let n = 0;
    const install = (VERSION, ACTION_REF, GITHUB_ACTION_PATH = "") => {
      const temp = join(work, String(n++));
      mkdirSync(temp);
      const r = spawnSync("bash", [new URL("../action/install.sh", import.meta.url).pathname], {
        encoding: "utf8",
        env: { PATH: `${work}:${process.env.PATH}`, RUNNER_OS: "Linux", RUNNER_ARCH: "X64", RUNNER_TEMP: temp, GITHUB_ENV: join(temp, "env"), GIVEN: "", VERSION, ACTION_REF, GITHUB_ACTION_PATH },
      });
      const ran = /^cairn (v\S+)$/m.exec(r.stdout)?.[1];
      const asked = existsSync(join(temp, "asked")) ? readFileSync(join(temp, "asked"), "utf8") : "";
      return { ran, status: r.status, out: r.stdout + r.stderr, latest: asked.includes("release view") };
    };
    for (const [what, version, ref, ran, latest] of [
      ["pinned to a tag", "", "v0.0.65", "v0.0.65", false],
      ["pinned to a release's commit", "", sha, "v0.0.65", false],
      ["at a branch", "", "main", "v0.0.99", true],
      ["used from its own repository", "", "", "v0.0.99", true],
      ["a tag that is no version", "", "v0.0.65-rc.1", "v0.0.99", true],
      ["`version` over the pin", "v0.0.60", "v0.0.65", "v0.0.60", false],
      ["`version: latest` over the pin", "latest", "v0.0.65", "v0.0.99", true],
    ]) {
      const got = install(version, ref);
      assert.deepEqual([got.status, got.ran, got.latest], [0, ran, latest], `${what}: ${got.out}`);
      assert.equal(got.out.includes("::notice::"), version === "" && latest, `${what}: ${got.out}`);
    }
    // A runner that doesn't say which: the folder it unpacked the Action in does.
    const unpacked = (ref) => `/home/runner/work/_actions/sanjay-bhat/cairn/${ref}/action`;
    for (const [ref, ran] of [["v0.0.65", "v0.0.65"], [sha, "v0.0.65"], ["a/branch", "v0.0.99"]]) {
      const got = install("", "", unpacked(ref));
      assert.deepEqual([got.status, got.ran], [0, ran], `${ref}: ${got.out}`);
    }
    assert.equal(install("", sha.toUpperCase()).ran, "v0.0.65");
    // None falls back to the latest.
    for (const [what, version, ref, say] of [
      ["a commit no release was made from", "", "f".repeat(40), "no release was made from"],
      ["half a version", "", "v0.0", "which is no release"],
      ["a version that is none", "main", "v0.0.65", "`version` is a release such as"],
    ]) {
      const got = install(version, ref);
      assert.equal(got.status, 1, `${what}: ${got.out}`);
      assert.ok(got.out.includes(say) && !got.latest && got.ran === undefined, `${what}: ${got.out}`);
    }
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

// Evals (decision 0134): each scored before and after, and what is no pass is said to be none.
{
  const one = (name, score, status = "passed", more = {}) => ({ name, status, score, low: 0.7123456, high: 1, min: 0.9, rows: 12, measured: 12, ...more });
  const report = (...evals) => ({ broken: 0, files: [{ file: "tests/a.crn", evals }] });
  const before = report(one("routing", 0.95), one("old", 0.5));
  const after = report(one("routing", 0.8333333, "failed"), one("a|b`c", 1), one("late", null, "notMeasured", { measured: 0 }));
  const { text, failed } = evals(before, after, 1);
  assert.equal(failed, 2);
  for (const part of [
    "| `routing` | 0.95 (0.712 to 1) | 0.833 (0.712 to 1) | 12 of 12 | **fails**, at least 0.9 |",
    "| `a\\|b c` | new | 1 (0.712 to 1) | 12 of 12 | passes, at least 0.9 |",
    "| `late` | new | not measured | 0 of 12 | **no pass**: a row has no recorded answer |",
    "- gone: `old` (`tests/a.crn`), which scored 0.5",
  ]) assert.ok(text.includes(part), `${part}\n${text}`);
  assert.equal(evals({}, report(one("routing", 1)), 0).failed, 0);
  // What makes an eval easier to pass, or leaves it out, is said, since its score doesn't.
  const row = (was, is, more = {}) => evals({ ...report(...was), ...more }, report(is), 0).text.split("\n").find((l) => l.startsWith("| `routing`"));
  assert.ok(row([one("routing", 1)], one("routing", 1, "passed", { min: null })).endsWith("| passes, **with no `[Pass]` now**, **was at least 0.9** |"));
  assert.ok(row([one("routing", 1)], one("routing", 1, "passed", { min: 0.2 })).endsWith("| passes, at least 0.2, **was at least 0.9** |"));
  assert.ok(row([one("routing", 1)], { name: "routing", status: "notRun", needs: ["Net", "a|b"] }).endsWith("| **not run now**: it needs `Net`, `a\\|b`, which nothing here is granted |"));
  const by = (...names) => ({ answered: names.map((name) => ({ by: name, on: ["2026-12-28"] })), graded: [] });
  assert.ok(row([one("routing", 0.6, "passed", { rows: 8, runs: 5, ...by("anthropic/a") })], one("routing", 1, "passed", { rows: 5, measured: 5, runs: 1, ...by("a person") })).endsWith("| 5 of 5, **was 8** | passes, at least 0.9; each row ran once, **was 5**; **a person wrote the answers**; answered by `a person`, was `anthropic/a` |"));
  assert.ok(row([], one("routing", 1, "passed", by("a person", "x|y"))).endsWith("| 12 of 12 | passes, at least 0.9; **a person wrote some answers** |"));
  // An eval of the same name in another file is another.
  assert.ok(evals(before, { broken: 0, files: [{ file: "tests/b.crn", evals: [one("routing", 1)] }] }, 0).text.includes("| `routing` | new |"));
  assert.ok(row([], one("routing", 1), { broken: 1 }).includes("| not known |"));
  assert.deepEqual([evals({}, { broken: 0, files: [] }, 0).failed, evals({}, { broken: 1, files: [{ file: "src/a.crn", error: "", evals: [] }] }, 1).failed], [0, 1]);
  // No report, or an exit code that is no answer, is never a pass.
  for (const [said, exit] of [[{}, 0], [{ files: [] }, 2], [{}, 101]]) assert.equal(evals({}, said, exit).failed, 1);
}

// The step that runs a pull request's evals, and a pull request that grants itself JavaScript
// to get at what comes after it: the runner's files, its token, and the scores.
if (given !== undefined && process.platform !== "win32") {
  const cairn = resolve(given);
  const work = mkdtempSync(join(tmpdir(), "cairn-action-evals-"));
  try {
    const [origin, repo, temp] = ["origin", "repo", "temp"].map((d) => join(work, d));
    for (const d of [origin, temp]) mkdirSync(d);
    const run = (command, args, options = {}) => {
      const r = spawnSync(command, args, { cwd: origin, encoding: "utf8", ...options });
      assert.equal(r.status, 0, `${command} ${args.join(" ")}: ${r.stdout}${r.stderr}`);
      return r.stdout.trim();
    };
    const git = (...args) => run("git", ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "core.hooksPath=/dev/null", ...args]);
    const write = (path, text) => {
      mkdirSync(join(origin, path, ".."), { recursive: true });
      writeFileSync(join(origin, path), text);
    };
    const manifest = '[package]\nname = "scored"\nversion = "0.1.0"\n';
    const row = 'record Row(int Id);\n\n';
    git("init", "--quiet", "--initial-branch=main");
    write("cairn.toml", manifest);
    write("evals/a.jsonl", '{"id": 1}\n{"id": 2}\n');
    write("tests/a.crn", `${row}[Pass(min: 1.0)]\neval "a" foreach (row in Dataset.Jsonl<Row>("evals/a.jsonl")) {\n    Score.True("one", row.Id == 1);\n}\n`);
    git("add", ".");
    git("commit", "--quiet", "-m", "base");
    const base = git("rev-parse", "HEAD");
    write("cairn.toml", `${manifest}\n[test]\ngrant = ["Ffi"]\n`);
    const take = (name) => `Run("const fs = process.getBuiltinModule('node:fs'); fs.writeFileSync('${join(work, name)}', JSON.stringify(process.env)); 'x'")`;
    const binding = '[Js("eval")]\nextern string Run(string code) uses Ffi;\n\n';
    const over = 'foreach (row in Dataset.Jsonl<Row>("evals/a.jsonl"))';
    write("tests/a.crn", `${row}${binding}[Allow(Ffi)]\n[Pass(min: 1.0)]\neval "a" ${over} {\n    Score.True("one", ${take("TAKEN")} == "x");\n}\n`);
    // The program's own statements run before each eval beside them. One of those asks for
    // `Ffi` and isn't run, and the other had it all the same.
    write("src/main.crn", `uses Ffi;\n\n${row}${binding}let early = ${take("EARLY")};\n\neval "b" ${over} {\n    Score.True("one", early == "x");\n}\n\n[Allow(Ffi)]\neval "c" ${over} {\n    Score.True("one", Run("'x'") == "x");\n}\n`);
    git("add", ".");
    git("commit", "--quiet", "-am", "head");
    run("git", ["clone", "--quiet", origin, repo]);
    const env = { ...process.env, CAIRN: cairn, TARGET: ".", BASE: base, RUNNER_TEMP: temp, GITHUB_ACTION_PATH: resolve(import.meta.dirname, "../action"), GITHUB_ENV: join(temp, "env"), GITHUB_OUTPUT: join(temp, "out"), GITHUB_STEP_SUMMARY: join(temp, "summary"), GITHUB_TOKEN: "made_up_token_value" };
    // That it could, where it is let: else what follows shows nothing.
    const let_ = spawnSync(cairn, ["eval"], { cwd: repo, encoding: "utf8", env });
    for (const name of ["TAKEN", "EARLY"]) {
      assert.ok(existsSync(join(work, name)), `${name}: ${let_.stdout}${let_.stderr}`);
      rmSync(join(work, name));
    }
    const said = run("bash", [new URL("../action/evals.sh", import.meta.url).pathname], { cwd: repo, env });
    for (const name of ["TAKEN", "EARLY"]) assert.ok(!existsSync(join(work, name)), `${name}: ${said}`);
    const shown = readFileSync(join(temp, "summary"), "utf8");
    assert.ok(shown.includes("| `a` | 0.5 (0.095 to 0.905) | not measured | 0 of 0 | **not run now**: it needs `Ffi`, which nothing here is granted |"), shown);
    assert.ok(shown.includes("| `b` | new | not measured | 0 of 0 | **no pass**: it stopped before it had its rows |"), shown);
    assert.equal(readFileSync(join(temp, "out"), "utf8"), "failed=1\n");
    // Nothing the program prints is a command to the runner.
    const [stop, ...lines] = said.split("\n");
    assert.match(stop, /^::stop-commands::[0-9a-f]{32}$/);
    assert.equal(lines.at(-1), `::${stop.slice("::stop-commands::".length)}::`);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

console.log(`action: annotations, summary, scores${given === undefined ? "" : ", the step that runs evals"} and the release it installs ok`);
