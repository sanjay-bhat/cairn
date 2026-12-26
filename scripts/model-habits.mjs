// What a model gets wrong when it writes Cairn, and whether the compiler's messages put it
// right. Not a score: the benchmark (scripts/bench-models.mjs) has those. This asks each
// question once, many at a time, through Anthropic's Message Batches API at half price
// (platform.claude.com/docs/en/build-with-claude/batch-processing), and says which guesses
// come up again and again.
//
//   node scripts/model-habits.mjs send --run <folder> --set habits|repairs --model <id>
//        --repeats N --ledger <file> --step <name> --max-dollars X [--only <part of a name>]
//        [--arms message,bare] [--max-tokens N] [--dry]
//   node scripts/model-habits.mjs collect --run <folder> --ledger <file> [--minutes N]
//   node scripts/model-habits.mjs judge --run <folder> [--cairn <compiler>] [--parts N]
//   node scripts/model-habits.mjs tally --run <folder>
//
// Two sets:
//   habits   every task of the benchmark's two sets, with `docs/language.md` as all the
//            model knows of Cairn: what a coding agent reads. The hidden tests judge.
//   repairs  every broken program of tests/corpus/errors, without its comments, which say
//            what is wrong. `message` shows the compiler's message with it, `bare` doesn't.
//            Fixed is a file that checks and still declares what it did.
//
// Money: before a batch is sent, the most it could cost is written in the ledger, and it isn't
// sent if that takes the step past --max-dollars or all the steps past MONTH. Once collected,
// what it did cost takes that line's place. A batch whose sending failed halfway keeps its
// line: it may be running. The key comes from ANTHROPIC_API_KEY, goes to the API's address
// alone, and no process started here is given it.

import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { answerFor, evaluate, extractCode, loadTasks } from "./bench-models.mjs";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const CORPUS = join(ROOT, "tests/corpus/errors");
/** Dollars per million tokens, asked one at a time: a batch is half. Checked 25 December 2026. */
const PRICES = {
  "claude-haiku-5-5": { input: 0.1, output: 0.5 },
  "claude-sonnet-5-6": { input: 2, output: 10 },
  "claude-opus-5-6": { input: 4, output: 20 },
};
/** The most all steps together may cost: the maintainer's limit is $90 a month. */
const MONTH = 85;
const VERSION = "2026-10-21";
const FIXER =
  "You fix programs written in Cairn, a programming language with C#-style syntax, Rust-style types and `uses` clauses for permissions. Change as little as you can: keep every declaration, and what the program is for. Reply with the whole corrected file in one ```cairn code block.";

const fail = (message) => {
  console.error(message);
  process.exit(2);
};
const lines = (file) => (existsSync(file) ? readFileSync(file, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l)) : []);
const add = (file, row) => appendFileSync(file, JSON.stringify(row) + "\n");

// ------------------------------------------------------------------ money

/** What the ledger holds, by batch: what it cost, or the most it could until that is known. */
export function spent(ledger, step) {
  const batches = new Map();
  for (const l of lines(ledger)) batches.set(l.entry, { ...batches.get(l.entry), ...l });
  return [...batches.values()].filter((b) => step === undefined || b.step === step).reduce((n, b) => n + (b.dollars ?? b.most), 0);
}

/** The most a batch could cost: a token is seldom under two bytes, and every answer the longest allowed. */
export function most(requests, price) {
  const input = requests.reduce((n, r) => n + Buffer.byteLength(JSON.stringify(r.params)) / 2, 0);
  const output = requests.reduce((n, r) => n + r.params.max_tokens, 0);
  return (input * price.input + output * price.output) / 2 / 1e6;
}

export function cost(usage, price) {
  const input = (usage.input_tokens ?? 0) + 2 * (usage.cache_creation_input_tokens ?? 0) + (usage.cache_read_input_tokens ?? 0);
  return (input * price.input + (usage.output_tokens ?? 0) * price.output) / 2 / 1e6;
}

// ------------------------------------------------------------------ what is asked

/** A broken program without the comments that say what is wrong with it; `///` is code. */
export function uncommented(text) {
  let inText = false;
  const kept = [];
  for (const line of text.split("\n")) {
    if (!inText && /^\s*\/\/(?!\/)/.test(line)) continue;
    if ((line.match(/"""/g) ?? []).length % 2 === 1) inText = !inText;
    kept.push(line);
  }
  return kept.join("\n").trim() + "\n";
}

/** What `cairn check` says of a file on its own: its errors, or null where there are none. */
function check(cairn, code) {
  const dir = mkdtempSync(join(tmpdir(), "cairn-habits-"));
  try {
    writeFileSync(join(dir, "program.crn"), code);
    const r = spawnSync(cairn, ["check", "program.crn"], { cwd: dir, encoding: "utf8", timeout: 20_000 });
    if (r.status === 0) return null;
    return (r.stderr || r.stdout || `the compiler ended with ${r.status ?? r.signal}`).trim();
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}
const codesOf = (said) => (said.match(/^error\[(C\d{4})\]/gm) ?? []).map((e) => e.slice(6, 11));

function habits({ only }) {
  // As scripts/build-npm.mjs puts it in the package, but for where its links lead.
  const language = readFileSync(join(ROOT, "docs/language.md"), "utf8").replace(/^<!-- .*? -->\n/gm, "");
  const tasks = [...loadTasks(null), ...loadTasks(null, "codemode").map((t) => ({ ...t.views.cairn, id: `codemode-${t.id}` }))];
  return tasks
    .filter((t) => !only || t.id.includes(only))
    .map((t) => ({ item: t.id, arm: "language", system: `${language}\n\n---\n\n${answerFor(t)}`, user: `${t.prompt.trim()}\n\n${answerFor(t)}` }));
}

function repairs({ only, arms, cairn }) {
  const asks = [];
  for (const f of readdirSync(CORPUS).filter((f) => f.endsWith(".crn")).sort()) {
    const item = f.slice(0, -4);
    if (only && !item.includes(only)) continue;
    const code = uncommented(readFileSync(join(CORPUS, f), "utf8"));
    const said = check(cairn, code);
    // Some are about a comment, or only warn.
    if (said === null) continue;
    for (const arm of arms) {
      const tail = arm === "message" ? `\n\nThe compiler says:\n\n\`\`\`text\n${said}\n\`\`\`` : "";
      asks.push({ item, arm, system: FIXER, user: `This file doesn't compile:\n\n\`\`\`cairn\n${code}\`\`\`${tail}`, code, codes: codesOf(said) });
    }
  }
  return asks;
}

// ------------------------------------------------------------------ the API

/** The key, taken out of the environment before any other process is started. */
let key;

function api(o) {
  if (!key) fail("ANTHROPIC_API_KEY isn't set");
  const headers = { "x-api-key": key, "anthropic-version": VERSION, "content-type": "application/json" };
  return async (path, body) => {
    const res = await fetch(`${o.base}${path}`, { method: body ? "POST" : "GET", headers, body: body && JSON.stringify(body), redirect: "error", signal: AbortSignal.timeout(300_000) });
    const text = await res.text();
    if (!res.ok) throw Object.assign(new Error(`${path} answered ${res.status}: ${text.slice(0, 400)}`), { status: res.status });
    return text;
  };
}

async function send(o) {
  const price = PRICES[o.model] ?? fail(`no price for ${o.model}: check it on the provider's page and add it`);
  if (!(o.maxDollars > 0) || !o.ledger || !o.step) fail("a batch needs --ledger, --step and --max-dollars");
  const asks = o.set === "habits" ? habits(o) : o.set === "repairs" ? repairs(o) : fail("--set is habits or repairs");
  const batch = `${o.set}-${o.model}-${Date.now().toString(36)}`;
  const requests = [];
  const about = {};
  asks.forEach((a, i) => {
    for (let repeat = 1; repeat <= o.repeats; repeat++) {
      const id = `a${i}-r${repeat}`;
      about[id] = { item: a.item, arm: a.arm, repeat };
      requests.push({ custom_id: id, params: { model: o.model, max_tokens: o.maxTokens, system: a.system, messages: [{ role: "user", content: a.user }] } });
    }
  });
  if (requests.length === 0) fail("nothing to ask");
  const worst = most(requests, price);
  const before = { step: spent(o.ledger, o.step), all: spent(o.ledger) };
  console.log(`${requests.length} questions for ${o.model}: at most $${worst.toFixed(2)}. ${o.step} has used $${before.step.toFixed(2)} of $${o.maxDollars}, and every step $${before.all.toFixed(2)} of $${MONTH}.`);
  if (before.step + worst > o.maxDollars) fail("not sent: it could go past --max-dollars");
  if (before.all + worst > MONTH) fail("not sent: it could go past the month's limit");
  if (o.dry) return console.log(`\n${asks[0].system.slice(-600)}\n\n=====\n\n${asks[0].user}`);
  const post = api(o);
  mkdirSync(o.run, { recursive: true });
  add(o.ledger, { entry: batch, at: new Date().toISOString(), step: o.step, model: o.model, questions: requests.length, most: worst });
  let id;
  try {
    id = JSON.parse(await post("/v1/messages/batches", { requests })).id;
  } catch (e) {
    // Turned down, so nothing runs. Anything else may have been taken in, and keeps its line.
    if (e.status >= 400 && e.status < 500) add(o.ledger, { entry: batch, dollars: 0, failed: e.message.slice(0, 200) });
    throw e;
  }
  const items = Object.fromEntries(asks.map((a) => [`${a.item}|${a.arm}`, { code: a.code, codes: a.codes }]));
  add(join(o.run, "batches.jsonl"), { batch, id, at: new Date().toISOString(), set: o.set, model: o.model, effort: "the model's default", maxTokens: o.maxTokens, asked: createHash("sha256").update(JSON.stringify(asks.map((a) => [a.system, a.user]))).digest("hex").slice(0, 12), about, items });
  console.log(`sent as ${id}`);
}

async function collect(o) {
  const get = api(o);
  const file = join(o.run, "answers.jsonl");
  const until = Date.now() + o.minutes * 60_000;
  for (const b of lines(join(o.run, "batches.jsonl"))) {
    if (lines(file).some((a) => a.batch === b.batch)) continue;
    let state;
    for (;;) {
      state = JSON.parse(await get(`/v1/messages/batches/${b.id}`));
      if (state.processing_status === "ended") break;
      if (Date.now() > until) return console.log(`${b.batch} is still running: ${JSON.stringify(state.request_counts)}. Collect again later.`);
      await new Promise((r) => setTimeout(r, o.pause * 1000));
    }
    let dollars = 0;
    const rows = (await get(`/v1/messages/batches/${b.id}/results`)).split("\n").filter(Boolean).map((l) => {
      const { custom_id, result } = JSON.parse(l);
      const m = result.message;
      if (m) dollars += cost(m.usage, PRICES[b.model]);
      const text = m?.content?.filter((c) => c.type === "text").map((c) => c.text).join("") ?? null;
      return { batch: b.batch, set: b.set, model: b.model, served: m?.model, ...b.about[custom_id], result: result.type, stop: m?.stop_reason, tokensIn: m?.usage.input_tokens, tokensOut: m?.usage.output_tokens, text, ...(result.error ? { error: JSON.stringify(result.error).slice(0, 300) } : {}) };
    });
    appendFileSync(file, rows.map((r) => JSON.stringify(r) + "\n").join(""));
    add(o.ledger, { entry: b.batch, dollars });
    console.log(`${b.batch}: ${JSON.stringify(state.request_counts)}, $${dollars.toFixed(4)}`);
  }
  console.log(`every step so far: $${spent(o.ledger).toFixed(2)}`);
}

// ------------------------------------------------------------------ judging

/** The names a file declares, as far as reading its lines can tell. */
const declared = (code) => new Set([...code.matchAll(/^\s*(?:public |private |async |extern )*(?:record|enum|class|interface|capability|type)\s+([A-Z]\w*)|^\s*(?:public |private |async |extern )*[A-Za-z_][\w<>,.?\[\]() ]*\s([A-Z]\w*)(?:<[^>]*>)?\(.*\)[^;]*(?:\{|=>)/gm)].map((m) => m[1] ?? m[2]));
const size = (code) => uncommented(code).replace(/\s/g, "").length;

/** Whether an answer mends a program: it checks, and still is that program. */
export function mended(cairn, code, answer) {
  if (answer === null) return { outcome: "no-code" };
  const said = check(cairn, answer);
  if (said !== null) return { outcome: "still-broken", errors: codesOf(said), feedback: said };
  const lost = [...declared(code)].filter((n) => !new RegExp(`\\b${n}\\b`).test(answer));
  if (lost.length > 0) return { outcome: "gutted", lost };
  return size(answer) < 0.5 * size(code) ? { outcome: "gutted", lost: [] } : { outcome: "fixed" };
}

/** Judges in `--parts` processes at once, each with its share of the questions. */
async function judge(o) {
  if (o.part === undefined) {
    const parts = Array.from({ length: o.parts }, (_, i) => spawn(process.execPath, [fileURLToPath(import.meta.url), "judge", "--run", o.run, "--cairn", o.cairn, "--parts", String(o.parts), "--part", String(i)], { stdio: "inherit" }));
    const ended = await Promise.all(parts.map((p) => new Promise((ok) => p.on("close", ok))));
    if (ended.some((code) => code !== 0)) fail("a part of the judging failed: run it again, and it goes on from there");
    return;
  }
  const mine = (item) => createHash("sha256").update(item).digest()[0] % o.parts === o.part;
  const file = join(o.run, "judged.jsonl");
  const done = new Set(lines(file).map((j) => j.key));
  const tasks = new Map([...loadTasks(null).map((t) => [t.id, t]), ...loadTasks(null, "codemode").map((t) => [`codemode-${t.id}`, t.views.cairn])]);
  const items = Object.assign({}, ...lines(join(o.run, "batches.jsonl")).map((b) => Object.fromEntries(Object.entries(b.items).map(([k, v]) => [`${b.batch}|${k}`, v]))));
  // The same answer to the same question is judged once.
  const known = new Map();
  let n = 0;
  for (const a of lines(file.replace("judged", "answers"))) {
    const key = `${a.batch}|${a.item}|${a.arm}|${a.repeat}`;
    if (done.has(key) || !mine(a.item)) continue;
    const { text, ...rest } = a;
    const answer = text === null ? null : extractCode(text);
    const same = `${a.batch}|${a.item}|${a.result}|${answer}`;
    let verdict = known.get(same);
    if (verdict === undefined) {
      const dir = mkdtempSync(join(tmpdir(), "cairn-habits-"));
      try {
        verdict = a.result !== "succeeded" ? { outcome: a.result } : a.set === "habits" ? evaluate(o.cairn, answer, tasks.get(a.item), dir) : mended(o.cairn, items[`${a.batch}|${a.item}|${a.arm}`].code, answer);
      } finally {
        rmSync(dir, { recursive: true, force: true });
      }
      known.set(same, verdict);
    }
    add(file, { key, ...rest, ...verdict, answer, was: items[`${a.batch}|${a.item}|${a.arm}`]?.codes });
    n++;
  }
  console.log(`${n} judged`);
}

// ------------------------------------------------------------------ what comes up again

/** Each error of a compiler's text: its code, its first line, the line of code and the note under it. */
export function errorsIn(said) {
  return [...said.matchAll(/^error\[(C\d{4})\]: (.*)\n(?:\s+--> .*\n)?(?:\s+\|\n)?(?:\s*\d+ \| (.*)\n)?/gm)].map((m) => ({ code: m[1], says: m[2], line: (m[3] ?? "").trim() }));
}

function tally(o) {
  const judged = lines(join(o.run, "judged.jsonl"));
  const count = (rows, by) => {
    const m = new Map();
    for (const r of rows) m.set(by(r), (m.get(by(r)) ?? 0) + 1);
    return [...m].sort((a, b) => b[1] - a[1]);
  };
  for (const [group, n] of count(judged, (j) => `${j.set} ${j.model} ${j.arm}`).sort()) {
    const rows = judged.filter((j) => `${j.set} ${j.model} ${j.arm}` === group);
    console.log(`\n## ${group}: ${n} answers\n${count(rows, (j) => j.outcome).map(([k, v]) => `${k} ${v}`).join(", ")}`);
    if (rows[0].set === "habits") {
      // The first error is the model's; those after it are often the same mistake again.
      const wrong = rows.filter((j) => j.outcome === "doesnt-compile");
      const first = wrong.map((j) => ({ ...(errorsIn(j.feedback)[0] ?? { code: j.errors?.[0], says: j.feedback }), item: j.item }));
      for (const [code, times] of count(first, (e) => e.code)) {
        console.log(`\n${code} ${times}`);
        for (const [says, t] of count(first.filter((e) => e.code === code), (e) => `${e.says}   <${e.line}>`).slice(0, o.top)) console.log(`   ${t}  ${says}`);
      }
      const other = rows.filter((j) => !["passed", "doesnt-compile"].includes(j.outcome));
      for (const [k, t] of count(other, (j) => `${j.outcome} ${j.item} ${(j.errors ?? j.failedTests ?? []).join(" ")}`)) console.log(`   ${t}  ${k}`);
    } else {
      for (const [item] of count(rows, (j) => j.item).sort()) {
        const of = rows.filter((j) => j.item === item);
        const bad = of.filter((j) => j.outcome !== "fixed");
        if (bad.length > 0) console.log(`   ${bad.length}/${of.length}  ${item}  ${count(bad, (j) => `${j.outcome}${j.errors ? ` ${j.errors.join(" ")}` : j.lost?.length ? ` without ${j.lost.join(" ")}` : ""}`).map(([k, v]) => `${v}× ${k}`).join("; ")}`);
      }
    }
  }
}

// ------------------------------------------------------------------ the command

function options(argv) {
  const o = { repeats: 1, arms: ["message"], maxTokens: 8000, minutes: 60, pause: 20, top: 12, parts: 4, base: "https://api.anthropic.com", cairn: join(ROOT, "target/debug/cairn") };
  const value = (i) => argv[i + 1] ?? fail(`${argv[i]} needs a value`);
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--dry") o.dry = true;
    else if (["--run", "--ledger", "--cairn"].includes(a)) o[a.slice(2)] = resolve(value(i++));
    else if (["--set", "--model", "--step", "--only", "--base"].includes(a)) o[a.slice(2)] = value(i++);
    else if (a === "--arms") o.arms = value(i++).split(",");
    else if (["--repeats", "--minutes", "--pause", "--top", "--parts", "--part"].includes(a)) o[a.slice(2)] = Number(value(i++));
    else if (a === "--max-tokens") o.maxTokens = Number(value(i++));
    else if (a === "--max-dollars") o.maxDollars = Number(value(i++));
    else fail(`unknown option ${a}`);
  }
  if (!o.run) fail("name the run's folder with --run");
  if (!Number.isInteger(o.repeats) || o.repeats < 1) fail("--repeats must be a whole number of 1 or more");
  return o;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  key = process.env.ANTHROPIC_API_KEY;
  delete process.env.ANTHROPIC_API_KEY;
  const [command, ...rest] = process.argv.slice(2);
  const run = { send, collect, judge, tally }[command] ?? fail("Usage: node scripts/model-habits.mjs send|collect|judge|tally --run <folder> ...");
  await run(options(rest));
}
