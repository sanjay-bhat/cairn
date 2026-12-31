// The Cairn GitHub Action's two reports (decision 0045, item 8):
//   annotate <check.json>                     each problem `cairn check` found, as an
//                                             annotation on the diff, with its fix, and
//                                             `errors=N` in the step's output.
//   summary <path> <base.json> <head.json> <check.json>
//                                             what the pull request changes in what the
//                                             code can reach, as Markdown.
//   evals <base.json> <head.json> <exit code>
//                                             what each eval scored before and after, as
//                                             Markdown, and `failed=N` in the step's output.
// All read only what `cairn check --format json`, `cairn check --emit reach` and
// `cairn eval --format json` print.
import { appendFileSync, readFileSync } from "node:fs";

/** A message as a workflow command carries it: `%`, CR and LF escaped. */
export function escapeData(s) {
  return String(s).replace(/%/g, "%25").replace(/\r/g, "%0D").replace(/\n/g, "%0A");
}

/** A property as a workflow command carries it: also `:` and `,`. */
export function escapeProperty(s) {
  return escapeData(s).replace(/:/g, "%3A").replace(/,/g, "%2C");
}

/** The workflow commands that put each diagnostic on the diff, and the number of errors.
 * `exitCode` is `cairn check`'s: 0 or 1 with a report is an answer; anything else, or no
 * report, means the check didn't run, which is never a pass. */
export function annotations(check, exitCode = 0) {
  const lines = [];
  let errors = 0;
  if (!Array.isArray(check.diagnostics) || ![0, 1].includes(Number(exitCode))) {
    lines.push(`::error title=Cairn::cairn check didn't run (exit code ${escapeData(exitCode)}, ${Array.isArray(check.diagnostics) ? "with" : "no"} report): check the path and the run's log.`);
    return { lines, errors: 1, failed: true };
  }
  for (const d of check.diagnostics ?? []) {
    const level = d.severity === "error" ? "error" : "warning";
    if (level === "error") errors++;
    const s = d.span ?? {};
    const props = [
      `file=${escapeProperty(d.file ?? "")}`,
      `line=${s.line ?? 1}`,
      `col=${s.column ?? 1}`,
      `endLine=${s.endLine ?? s.line ?? 1}`,
      `endColumn=${s.endColumn ?? s.column ?? 1}`,
      `title=${escapeProperty(`Cairn ${d.code}`)}`,
    ];
    let text = d.message;
    for (const n of d.notes ?? []) text += `\nnote: ${n}`;
    const fix = (d.fixes ?? [])[0];
    if (fix) text += `\nfix (${fix.certain ? "certain: cairn fix applies it" : "a guess"}): ${fix.message}`;
    lines.push(`::${level} ${props.join(",")}::${escapeData(text)}`);
  }
  return { lines, errors };
}

/** Code from the pull request, safe inside Markdown's backticks: one line, no backticks, cut. */
export function code(s) {
  const one = String(s ?? "").replace(/[`\r\n]/g, " ").trim();
  return one.length > 100 ? one.slice(0, 97) + "..." : one;
}

/** The members of `a` not in `b`, counted as multisets: `key` says what makes two equal. */
function added(a, b, key) {
  const left = new Map();
  for (const x of b) left.set(key(x), (left.get(key(x)) ?? 0) + 1);
  const out = [];
  for (const x of a) {
    const k = key(x);
    if (left.get(k)) left.set(k, left.get(k) - 1);
    else out.push(x);
  }
  return out;
}

const MOST = 15;

function listed(items, show) {
  const lines = items.slice(0, MOST).map(show);
  if (items.length > MOST) lines.push(`- and ${items.length - MOST} more`);
  return lines;
}

/** What the pull request changes in what the code can reach, as Markdown. */
export function summary(path, base, head, check) {
  const out = [`### Cairn: \`${code(path)}\``, ""];
  const errors = (check.diagnostics ?? []).filter((d) => d.severity === "error").length;
  const warnings = (check.diagnostics ?? []).length - errors;
  out.push(`**Check:** ${errors} error${errors === 1 ? "" : "s"}, ${warnings} warning${warnings === 1 ? "" : "s"}${errors ? ", each on the diff with its fix" : ""}.`, "");
  let changed = false;

  // Capabilities: what needs each, and where the chains of calls to it start.
  // With nothing inherited: a capability's name is the program's, and `constructor` or
  // `__proto__` found on a plain object would be `Object`'s own.
  const caps = (r) => Object.assign(Object.create(null), r.capabilities ?? {});
  const before = caps(base);
  const after = caps(head);
  const capLines = [];
  // One of the project's own, or a package's, says little by its name: what it is narrower
  // than is what the code can do with it (decision 0146).
  const wider = Object.assign(Object.create(null), head.narrower ?? {});
  for (const [cap, needs] of Object.entries(after)) {
    const was = before[cap] ?? [];
    const fresh = added(needs, was, (n) => n.name);
    if (!fresh.length) continue;
    const shown = typeof wider[cap] === "string" ? `**${cap}** (a narrower \`${code(wider[cap])}\`)` : `**${cap}**`;
    const label = was.length ? `${shown}, now also needed by` : `${shown}, new: needed by`;
    for (const n of fresh) {
      // Everything from the pull request goes inside code spans: a file named
      // `@someone [a](link)` is text there, not a mention or a link.
      const from = (n.reachedFrom ?? []).map((r) => `\`${code(r)}\``).join(", ") || "nothing yet";
      capLines.push(`- ${label} \`${code(n.name)}\` (\`${code(n.file)}:${Number(n.line) || 0}\`), reached from ${from}`);
    }
  }
  for (const [cap, needs] of Object.entries(before)) {
    const gone = added(needs, after[cap] ?? [], (n) => n.name);
    if (!(cap in after)) capLines.push(`- **${cap}** is no longer needed`);
    else for (const n of gone) capLines.push(`- **${cap}** is no longer needed by \`${code(n.name)}\``);
  }
  if (capLines.length) {
    changed = true;
    out.push("**What the code may do** (each capability a function declares with `uses`):", ...listed(capLines, (l) => l), "");
  }

  // JavaScript modules: each can do whatever the host can, whatever its bindings' `uses`
  // say (decision 0068), so a new one, or a new version of one, is shown.
  const moduleLine = (m) => (m.npm ? `the npm package \`${code(`${m.npm}@${m.version ?? ""}`)}\`` : `the file \`${code(m.file ?? "")}\``);
  const moduleKey = (m) => `${m.name}\u0000${m.npm ?? ""}\u0000${m.version ?? ""}\u0000${m.file ?? ""}`;
  const newModules = added(head.modules ?? [], base.modules ?? [], moduleKey);
  if (newModules.length) {
    changed = true;
    out.push(
      "**New JavaScript modules** (each can do whatever the host can):",
      ...listed(newModules, (m) => `- \`${code(m.name)}\`: ${moduleLine(m)}`),
      "",
    );
  }

  // Cairn packages (decision 0147): a new one, another version, and above all what its line in
  // `cairn.toml` allows it now that it didn't before.
  const packageWas = new Map((base.packages ?? []).map((p) => [p.name, p]));
  const packageNow = new Map((head.packages ?? []).map((p) => [p.name, p]));
  const packageLines = [];
  const at = (p) => `\`${code(`${p.name}${p.version ? `@${p.version}` : ""}`)}\`${p.version ? "" : ` in \`${code(p.folder)}\``}`;
  const allowed = (p) => [...(p.uses ?? []), ...(p.modules ?? [])];
  const spans = (all) => all.map((u) => `\`${code(u)}\``).join(", ");
  for (const [name, p] of packageNow) {
    const was = packageWas.get(name);
    const may = added(allowed(p), was ? allowed(was) : [], (u) => u);
    const more = may.length ? `, ${was ? "**now also allowed**" : "allowed"} ${spans(may)}` : was ? "" : ", allowed nothing";
    // What its code asks for, which the lock has: a new version of it, or of one that it uses.
    const wants = added(p.asks ?? [], was?.asks ?? [], (u) => u);
    const asks = wants.length ? `, and its code asks for ${spans(wants)}${was ? ", which it didn't" : ""}` : "";
    const says = `${p.direct ? "" : ", which another package uses"}${more}${asks}`;
    if (!was) packageLines.push(`- new: ${at(p)}${says}`);
    else if (at(was) !== at(p)) packageLines.push(`- ${at(was)} is now ${at(p)}${says}`);
    else if (may.length || wants.length) packageLines.push(`- ${at(p)}${says}`);
  }
  for (const [name, p] of packageWas) if (!packageNow.has(name)) packageLines.push(`- gone: ${at(p)}`);
  if (packageLines.length) {
    changed = true;
    out.push("**Packages** (each may do what its line in `cairn.toml` allows, and nothing else):", ...listed(packageLines, (l) => l), "");
  }

  // What the pinned npm packages bring (decision 0086): a dependency is held by the lock,
  // not by a pin, so each one added, gone, or at another version or hash is shown.
  const npmKey = (p) => `${p.name}\u0000${p.pin}`;
  const npmWas = new Map((base.npm ?? []).map((p) => [npmKey(p), p]));
  const npmNow = new Map((head.npm ?? []).map((p) => [npmKey(p), p]));
  const npmLines = [];
  const pkg = (p) => `\`${code(`${p.name}@${p.version}`)}\``;
  const why = (p) => (p.pinned ? `pinned as \`${code(p.pin)}\`` : `needed by \`${code(p.pin)}\``);
  for (const [k, p] of npmNow) {
    const was = npmWas.get(k);
    if (!was) npmLines.push(`- new: ${pkg(p)}, ${why(p)}`);
    else if (was.version !== p.version) npmLines.push(`- ${pkg(was)} is now ${pkg(p)}, ${why(p)}`);
    else if (was.integrity !== p.integrity) npmLines.push(`- ${pkg(p)}, ${why(p)}: **its hash changed** with its version the same: \`${code(was.integrity)}\` to \`${code(p.integrity)}\``);
  }
  for (const [k, p] of npmWas) if (!npmNow.has(k)) npmLines.push(`- gone: ${pkg(p)}, ${why(p)}`);
  if (npmLines.length) {
    changed = true;
    out.push("**What the pinned npm packages bring** (each is held by package-lock.json, so read these):", ...listed(npmLines, (l) => l), "");
  }

  // The interface: what other files and packages can use.
  const lines = (r) => String(r.interface ?? "").split("\n").filter((l) => l.trim() && !l.startsWith("namespace "));
  const plus = added(lines(head), lines(base), (l) => l.trim());
  const minus = added(lines(base), lines(head), (l) => l.trim());
  if (plus.length || minus.length) {
    changed = true;
    const diff = [...minus.map((l) => `- ${l}`), ...plus.map((l) => `+ ${l}`)];
    const shown = diff.slice(0, 40);
    if (diff.length > 40) shown.push(`  ... and ${diff.length - 40} more lines`);
    out.push("**The interface** (what other files and packages can use):", "", "```diff", ...shown.map((l) => l.replace(/```/g, "'''")), "```", "");
  }

  // Places that can stop the program, and holes left to fill.
  const key = (s) => `${s.kind ?? ""}\u0000${s.file}\u0000${s.code}`;
  const newSites = added(head.sites ?? [], base.sites ?? [], key);
  const goneSites = added(base.sites ?? [], head.sites ?? [], key);
  if (newSites.length || goneSites.length) {
    changed = true;
    const kinds = {};
    for (const s of newSites) kinds[s.kind] = (kinds[s.kind] ?? 0) + 1;
    const by = Object.entries(kinds).map(([k, n]) => `\`${k}\` +${n}`).join(", ");
    out.push(`**Places that can stop the program** (\`Unwrap\`, \`[]\`, \`panic\`, outside tests): ${newSites.length} new${by ? ` (${by})` : ""}, ${goneSites.length} gone.`);
    out.push(...listed(newSites, (s) => `- \`${code(s.file)}:${Number(s.line) || 0}\`: \`${code(s.code)}\``), "");
  }
  const newHoles = added(head.holes ?? [], base.holes ?? [], (h) => `${h.file}\u0000${h.code}`);
  if (newHoles.length) {
    changed = true;
    out.push(`**Holes left** (\`todo()\`): ${newHoles.length} new.`, ...listed(newHoles, (h) => `- \`${code(h.file)}:${Number(h.line) || 0}\`: \`${code(h.code)}\``), "");
  }
  // What the program logs (decision 0087): an event is its level, its template and its
  // attributes, wherever it moved to.
  const names = (e) => (e.attributes ?? []).map((a) => `${a.name}: ${a.type}`).join(", ");
  const eventKey = (e) => (e.with ? `with\u0000${names(e)}` : `${e.level}\u0000${e.event}\u0000${names(e)}`);
  const eventLine = (e) =>
    e.with
      ? `\`Log.With\` of \`${code(names(e))}\` (\`${code(e.file)}:${Number(e.line) || 0}\`)`
      : `${code(e.level)} \`${code(e.event)}\`${names(e) ? ` with \`${code(names(e))}\`` : ""} (\`${code(e.file)}:${Number(e.line) || 0}\`)`;
  if (Array.isArray(head.logs) && Array.isArray(base.logs)) {
    const newEvents = added(head.logs, base.logs, eventKey);
    const goneEvents = added(base.logs, head.logs, eventKey);
    if (newEvents.length || goneEvents.length) {
      changed = true;
      out.push(
        `**What the program logs**: ${newEvents.length} new or changed, ${goneEvents.length} gone.`,
        ...listed(newEvents, (e) => `- ${eventLine(e)}`),
        ...listed(goneEvents, (e) => `- gone: ${eventLine(e)}`),
        "",
      );
    }
  }

  // What crosses the program's edge (decision 0087): requests out, what a server takes and
  // answers, and the bindings to JavaScript.
  const types = (l) => (l ?? []).join(", ");
  const wire = (r) => r.wire ?? {};
  const wireLines = [];
  const outKey = (o) => `${o.call}\u0000${o.to}\u0000${types(o.reads)}\u0000${types(o.writes)}`;
  for (const o of added(wire(head).out ?? [], wire(base).out ?? [], outKey)) {
    const reads = o.reads?.length ? `, reading \`${code(types(o.reads))}\`` : "";
    const writes = o.writes?.length ? `, sending \`${code(types(o.writes))}\`` : "";
    wireLines.push(`- a request out: \`${code(o.call)}\` to \`${code(o.to)}\` in \`${code(o.in)}\` (\`${code(o.file)}:${Number(o.line) || 0}\`)${writes}${reads}`);
  }
  const serveKey = (v) => `${v.handler}\u0000${types(v.reads)}\u0000${types(v.writes)}`;
  for (const v of added(wire(head).serves ?? [], wire(base).serves ?? [], serveKey)) {
    wireLines.push(`- served by \`${code(v.handler)}\` (\`${code(v.file)}:${Number(v.line) || 0}\`), taking \`${code(types(v.reads)) || "no JSON"}\`, answering \`${code(types(v.writes)) || "no JSON"}\``);
  }
  const externKey = (x) => `${x.module}\u0000${x.js}\u0000${types(x.params)}\u0000${x.returns}`;
  for (const x of added(wire(head).externs ?? [], wire(base).externs ?? [], externKey)) {
    wireLines.push(`- a binding: \`${code(x.name)}(${code(types(x.params))})\` gives \`${code(x.returns)}\`, from \`${code(x.module ?? "the host")}\`'s \`${code(x.js ?? "?")}\` (\`${code(x.file)}:${Number(x.line) || 0}\`)`);
  }
  if (wireLines.length) {
    changed = true;
    out.push("**What crosses the program's edge** (new or changed):", ...listed(wireLines, (l) => l), "");
  }
  // The ledger (decision 0074, J-3): what each public or `[Tool]` declaration newly rests
  // on, itself or through what it calls.
  const flat = (r) => (r.restsOn ?? []).flatMap((d) => (d.restsOn ?? []).map((on) => ({ ...on, of: d.name, tool: d.tool, at: `${d.file}:${Number(d.line) || 0}` })));
  const restKey = (x) => `${x.of}\u0000${x.kind}\u0000${x.in}`;
  const restWord = { todo: "unfinished code (`todo()`)", panic: "a `panic`", Unwrap: "an `Unwrap`", extern: "a binding to JavaScript" };
  const newRests = added(flat(head), flat(base), restKey);
  if (newRests.length) {
    changed = true;
    out.push(
      "**What public code rests on** (itself or through what it calls):",
      ...listed(newRests, (x) => `- ${x.tool ? "the tool " : ""}\`${code(x.of)}\` (\`${code(x.at)}\`) now rests on ${restWord[x.kind] ?? `\`${code(x.kind)}\``} in \`${code(x.in)}\` (\`${code(x.file)}:${Number(x.line) || 0}\`)`),
      "",
    );
  }
  if (!changed) out.push("No change to what the code may do, what its npm packages bring, its interface, the places that can stop it, its holes, what it logs, what crosses its edge, or what its public code rests on.", "");
  out.push("<sub>Read from the code by `cairn check --emit reach`, without running it.</sub>");
  return out.join("\n") + "\n";
}

/** What each eval scored before and after, on the answers recorded at each, as Markdown, and
 * how many didn't pass. A report that isn't there is no pass, as in `annotations`. */
export function evals(base, head, exitCode = 0) {
  // Each eval, with the file it is in: null where there is no report.
  const every = (report) => (Array.isArray(report.files) ? report.files.flatMap((f) => (Array.isArray(f?.evals) ? f.evals.map((e) => ({ ...e, file: f.file })) : [])) : null);
  const [old, now] = [every(base) ?? [], every(head)];
  if (now === null || ![0, 1].includes(Number(exitCode))) {
    return { text: `\n**Evals:** \`cairn eval\` didn't run (exit code ${code(exitCode)}): see the run's log.\n`, failed: 1 };
  }
  const number = (n) => (typeof n === "number" ? String(Number(n.toFixed(3))) : "");
  const score = (e) => (typeof e?.score === "number" ? `${number(e.score)} (${number(e.low)} to ${number(e.high)})` : "not measured");
  const same = (a) => (b) => a.name === b.name && a.file === b.file;
  // What isn't in a report that lacks something may be in what it lacks.
  const half = Number(base.broken) > 0;
  const unsure = every(base) === null || half;
  const list = (names) => names.map((n) => `\`${code(n).replaceAll("|", "\\|")}\``).join(", ");
  const who = (e) => [...new Set([e?.answered, e?.graded].flatMap((some) => (Array.isArray(some) ? some.map((s) => s?.by) : [])).filter((by) => typeof by === "string"))].sort();
  const count = (n) => Number(n) || 0;
  const lines = now.map((e) => {
    const was = old.find(same(e));
    const ran = was !== undefined && was.status !== "notRun" && e.status !== "notRun";
    const [least, before] = [e.min, was?.min].map((n) => (typeof n === "number" ? `at least ${number(n)}` : null));
    // An eval that asks for less than it did passes more easily, which its score doesn't show.
    const asks = was === undefined || was.status === "notRun" || least === before ? (least === null ? "" : `, ${least}`) : `, ${least ?? "**with no `[Pass]` now**"}, **was ${before ?? "with none"}**`;
    const needs = Array.isArray(e.needs) ? list(e.needs) : "something";
    const why = { __proto__: null, passed: `passes${asks}`, failed: `**fails**${asks}`, notMeasured: "**no pass**: a row has no recorded answer", broken: "**no pass**: it stopped before it had its rows", notRun: `${was !== undefined && was.status !== "notRun" ? "**not run now**" : "not run"}: it needs ${needs}, which nothing here is granted` };
    // Fewer rows, fewer runs of each, and other answers move a score with no change to the
    // program. An answer a person wrote is said to be one, before or not.
    const more = [];
    if (ran && count(e.runs) !== count(was.runs)) more.push(`each row ran ${count(e.runs) === 1 ? "once" : `${count(e.runs)} times`}, **was ${count(was.runs)}**`);
    const [by, had] = [who(e), who(was)];
    if (by.includes("a person")) more.push(`**a person wrote ${by.length === 1 ? "the answers" : "some answers"}**`);
    if (ran && by.length > 0 && had.length > 0 && by.join() !== had.join()) more.push(`answered by ${list(by)}, was ${list(had)}`);
    const rows = `${count(e.measured)} of ${count(e.rows)}${ran && count(e.rows) !== count(was.rows) ? `, **was ${count(was.rows)}**` : ""}`;
    // A `|` ends a cell even in a code span, unless it is escaped.
    return `| \`${code(e.name).replaceAll("|", "\\|")}\` | ${was ? score(was) : unsure ? "not known" : "new"} | ${score(e)} | ${rows} | ${[why[e.status] ?? "**no pass**", ...more].join("; ")} |`;
  });
  const gone = old.filter((e) => !now.some(same(e))).map((e) => `- gone: \`${code(e.name)}\` (\`${code(e.file)}\`), which scored ${score(e)}`);
  const failed = Number(exitCode) === 0 ? 0 : Math.max(1, now.filter((e) => e.status !== "passed" && e.status !== "notRun").length + count(head.broken));
  if (lines.length === 0 && gone.length === 0) return { text: `\n**Evals:** ${failed ? "none ran, since not everything builds" : "there are none"}.\n`, failed };
  const shown = lines.slice(0, MOST);
  if (lines.length > MOST) shown.push(`| and ${lines.length - MOST} more | | | | |`);
  const text = ["", "**Evals**, before and after:", "", "| Eval | Before | After | Rows | |", "|---|---|---|---|---|", ...shown, "", ...listed(gone, (l) => l), ...(gone.length ? [""] : []), (half ? "<sub>Not everything built before the change, so what was there isn't known in full.</sub> " : "") + "<sub>Scored by `cairn eval` on the answers recorded with each, asking no model, so a score is as good as the recording that came with it: the average, and in brackets where it likely lies. Two ranges that overlap may differ by chance.</sub>", ""].join("\n");
  return { text, failed };
}

function readJson(path) {
  try {
    return JSON.parse(readFileSync(path, "utf8"));
  } catch {
    return {};
  }
}

const [, , command, ...rest] = process.argv;
if (command === "annotate") {
  // Workflow commands are read from standard output; the count goes to the step's output.
  const { lines, errors, failed } = annotations(readJson(rest[0]), rest[1] ?? 0);
  for (const l of lines) process.stdout.write(l + "\n");
  if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, `errors=${errors}\n`);
  if (failed) process.exit(1);
} else if (command === "summary") {
  const [path, base, head, check] = rest;
  process.stdout.write(summary(path, readJson(base), readJson(head), readJson(check)));
} else if (command === "evals") {
  const [base, head, exitCode] = rest;
  const { text, failed } = evals(readJson(base), readJson(head), exitCode ?? 0);
  process.stdout.write(text);
  if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, `failed=${failed}\n`);
} else if (command !== undefined) {
  process.stderr.write("usage: cairn-action.mjs annotate <check.json> | summary <path> <base.json> <head.json> <check.json> | evals <base.json> <head.json> <exit code>\n");
  process.exit(2);
}
