// Opens the playground in real browsers and runs programs there, as a visitor would:
//
//   node scripts/test-play-page.mjs target/site [chromium,firefox]
//   node scripts/test-play-page.mjs https://cairnlang.ing/ [chromium]
//
// `test-playground.mjs` tests the parts of the page in Node, which has what a page lacks.
// v0.1.5 passed it, and the playground it published ran nothing (28 December 2026). A folder
// is served with the headers the site is published with. An address is tried for up to three
// minutes, since a page just published isn't everywhere at once.
//
// The browsers are Playwright's, pinned in `tests/hosts`.

import { createServer } from "node:http";
import { existsSync, readFileSync, statSync } from "node:fs";
import { extname, join, resolve } from "node:path";
import assert from "node:assert/strict";

const [where, browsers = "chromium"] = process.argv.slice(2);
if (where === undefined) {
  console.error("usage: node scripts/test-play-page.mjs <the built site, or an address> [chromium,firefox]");
  process.exit(2);
}
const playwright = await import(new URL("../tests/hosts/node_modules/playwright-core/index.mjs", import.meta.url));

const TYPES = { ".html": "text/html; charset=utf-8", ".mjs": "text/javascript", ".js": "text/javascript", ".wasm": "application/wasm", ".json": "application/json", ".woff2": "font/woff2", ".png": "image/png", ".svg": "image/svg+xml" };

/** Serves the built site from this machine, with the headers `_headers` gives every page. */
async function serve(folder) {
  const site = resolve(folder);
  const headers = {};
  let every = false;
  for (const line of readFileSync(join(site, "_headers"), "utf8").split("\n")) {
    if (/^\S/.test(line)) every = line.trim() === "/*";
    else if (every && line.includes(":")) headers[line.slice(0, line.indexOf(":")).trim()] = line.slice(line.indexOf(":") + 1).trim();
  }
  assert.ok(headers["Content-Security-Policy"], "the site's `_headers` gives no Content-Security-Policy");
  const server = createServer((req, res) => {
    let file = join(site, decodeURIComponent(new URL(req.url, "http://x").pathname));
    if (existsSync(file) && statSync(file).isDirectory()) file = join(file, "index.html");
    if (!file.startsWith(site) || !existsSync(file)) return res.writeHead(404).end();
    res.writeHead(200, { ...headers, "content-type": TYPES[extname(file)] ?? "application/octet-stream" });
    res.end(readFileSync(file));
  });
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  return { address: `http://127.0.0.1:${server.address().port}/`, close: () => server.close() };
}

// What a visitor may write, and what the page says of it.
const PROGRAMS = [
  ["a line that prints", 'Console.Print("hi");\n', "hi\n"],
  [
    "JSON, time and `args`",
    'using Std.Json;\nusing Std.Time;\nrecord P(string Name, long Id);\nConsole.Print(Json.Read<P>("{\\"name\\": \\"Ana\\", \\"id\\": 9007199254740993}"));\nConsole.Print(Duration.Seconds(90));\nConsole.Print(args);\n',
    'Ok(P(Name: "Ana", Id: 9007199254740993))\n1m30s\n[]\n',
  ],
  ["files, which a page has none of", 'using Std.Fs;\nuses Fs;\nConsole.Print(await Fs.ReadText("a"));\n', "The playground can't run this: this program uses `Fs`, which its host doesn't grant\n"],
  ["piped input, the same", "uses Stdin;\nConsole.Print(await Console.ReadLine());\n", "The playground can't run this: this program uses `Stdin`, which its host doesn't grant\n"],
  ["a mistake", "Console.Print(nothing);\n", "The program has errors, so there's nothing to run. They're under Problems.\n"],
];

async function visit(name, address) {
  const browser = await playwright[name].launch();
  try {
    const page = await browser.newPage();
    const broken = [];
    page.on("pageerror", (e) => broken.push(String(e)));
    await page.goto(new URL("play/", address).href);
    await page.waitForFunction(() => !document.querySelector("#run").disabled, null, { timeout: 60_000 });
    // The button reads Stop from the click until the run is over.
    const run = async () => {
      await page.click("#run");
      await page.waitForFunction(() => !document.querySelector("#run").classList.contains("stop"), null, { timeout: 30_000 });
      return page.evaluate(() => ({ said: document.querySelector("#out").textContent, wrong: document.querySelector("#out .e")?.textContent ?? "" }));
    };
    const first = await run();
    assert.equal(first.wrong, "", `${name}: the program the page opens with`);
    assert.notEqual(first.said, "", `${name}: the program the page opens with printed nothing`);
    for (const [what, source, said] of PROGRAMS) {
      await page.fill("#source", source);
      assert.equal((await run()).said, said, `${name}: ${what}`);
    }
    const examples = await page.$$eval("#examples option", (all) => all.map((o) => o.value).filter(Boolean));
    assert.ok(examples.length >= 5, `${name}: the page offers ${examples.length} examples`);
    for (const example of examples) {
      await page.selectOption("#examples", example);
      const { said, wrong } = await run();
      assert.equal(wrong, "", `${name}: the example ${example}`);
      assert.notEqual(said, "", `${name}: the example ${example} printed nothing`);
    }
    assert.deepEqual(broken, [], `${name}: errors on the page`);
    return 1 + PROGRAMS.length + examples.length;
  } finally {
    await browser.close();
  }
}

const live = /^https?:\/\//.test(where);
const site = live ? { address: where.endsWith("/") ? where : `${where}/`, close: () => {} } : await serve(where);
const until = Date.now() + (live ? 180_000 : 0);
let failed = false;
for (const name of browsers.split(",")) {
  for (;;) {
    try {
      console.log(`the playground in ${name}: ${await visit(name, site.address)} programs, as expected`);
      break;
    } catch (e) {
      if (Date.now() < until) {
        console.log(`${name}: not yet (${String(e.message).split("\n")[0]})`);
        await new Promise((ok) => setTimeout(ok, 15_000));
        continue;
      }
      failed = true;
      console.error(`FAILED: ${e.stack ?? e}`);
      break;
    }
  }
}
site.close();
process.exitCode = failed ? 1 : 0;
