// Opens the film app's shop in real browsers and does there what a visitor would:
//
//   node scripts/test-films-page.mjs --cairn target/debug/cairn [chromium,firefox] [--software] [--share 1/2]
//
// `apps/films` is run as it is, from a copy, with a stand-in for the model that says one thing
// and counts how often it is asked: the page may ask it only where its reader said so. The
// browsers are Playwright's, pinned in `tests/hosts`. `--software` draws with no graphics card, as a
// machine of GitHub's has to, and `--share` runs a part of the tests, so that parts can run beside
// each other.

import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { cpSync, mkdtempSync, rmSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const software = process.argv.includes("--software") || process.platform !== "darwin";
const args = process.argv.slice(2).filter((a) => a !== "--software");
const [share, shares] = args.includes("--share") ? args.splice(args.indexOf("--share"), 2)[1].split("/").map(Number) : [1, 1];
const cairn = resolve(args[args.indexOf("--cairn") + 1] ?? "");
const browsers = args.filter((a, i) => a !== "--cairn" && args[i - 1] !== "--cairn")[0] ?? "chromium,firefox";
if (!args.includes("--cairn")) {
  console.error("usage: node scripts/test-films-page.mjs --cairn <the cairn command> [chromium,firefox]");
  process.exit(2);
}
const playwright = await import(new URL("../tests/hosts/node_modules/playwright-core/index.mjs", import.meta.url));

const pause = (ms) => new Promise((ok) => setTimeout(ok, ms));

// What the model says: a film there is, by its number, and something no page may run.
const SAID = ["Slow and quiet: Solaris", " [593]. <img src=x onerror=", "\"document.title='had'\"> Enjoy."];
let asked = 0;
let left = 0; // answers nobody stayed for
const model = createServer((req, res) => {
  let body = "";
  req.setEncoding("utf8");
  req.on("data", (d) => (body += d));
  req.on("end", async () => {
    asked++;
    res.on("close", () => { if (!res.writableFinished) left++; });
    res.writeHead(200, { "content-type": "text/event-stream" });
    const say = (type, data) => res.write(`event: ${type}\ndata: ${JSON.stringify({ type, ...data })}\n\n`);
    say("message_start", { message: { id: "msg_1", type: "message", role: "assistant", model: "claude-haiku-5-5", content: [], stop_reason: null, stop_sequence: null, usage: { input_tokens: 900, output_tokens: 1 } } });
    say("content_block_start", { index: 0, content_block: { type: "text", text: "" } });
    for (const text of SAID) {
      say("content_block_delta", { index: 0, delta: { type: "text_delta", text } });
      if (/slowly/.test(body)) await pause(software ? 2500 : 500);
    }
    if (/half of it/.test(body)) { say("error", { error: { type: "api_error", message: "no more" } }); res.end(); return; }
    say("content_block_stop", { index: 0 });
    say("message_delta", { delta: { stop_reason: "end_turn", stop_sequence: null }, usage: { output_tokens: 30 } });
    say("message_stop", {});
    res.end();
  });
});
await new Promise((ok) => model.listen(0, "127.0.0.1", ok));

const folder = mkdtempSync(join(tmpdir(), "cairn-films-"));
cpSync(new URL("../apps/films/", import.meta.url), folder, { recursive: true, filter: (from) => !/[\\/](data[\\/][^\\/]*\.db.*|\.cairn)$/.test(from) });
const env = { ...process.env, ANTHROPIC_API_KEY: "sk_demo_films" };
const made = spawnSync(cairn, ["db", "migrate", "--apply"], { cwd: folder, env, encoding: "utf8" });
assert.equal(made.status, 0, made.stderr);
const app = spawn(cairn, ["run", "--listen", "127.0.0.1:0", "--model", `default=anthropic/claude-haiku-5-5 url http://127.0.0.1:${model.address().port} price in=0.10,out=0.50`], { cwd: folder, env, stdio: ["ignore", "pipe", "pipe"] });
// Stopped from outside, this script never reaches its `finally`, and a server outlives whoever started it: seven were
// still running the next morning.
process.on("exit", () => app.kill());
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP", "SIGALRM"]) process.once(signal, () => process.exit(1));
let log = "";
const address = await new Promise((ok, no) => {
  const read = (d) => {
    log += d;
    const found = /http:\/\/127\.0\.0\.1:\d+/.exec(log);
    if (found) ok(found[0]);
  };
  app.stdout.on("data", read);
  app.stderr.on("data", read);
  app.on("exit", () => no(new Error(`the app ended before it listened:\n${log}`)));
});

const liked = async () => (await (await fetch(`${address}/liked`)).json()).map((f) => f.title);

/** Waits for something to be true of a page. The page lets nobody make code of text, Playwright's
 * own way of waiting included, so it is asked from outside. */
async function until(page, what, limit = software ? 60_000 : 20_000) {
  for (const end = Date.now() + limit; ; await pause(40)) {
    // One page may be giving way to another just as it is asked.
    if (await page.evaluate(what).catch((e) => { if (!/context was destroyed/.test(e.message)) throw e; })) return;
    if (Date.now() > end) throw new Error(`never came true: ${what}`);
  }
}

/** A page with the shop open, and what its console complained of. */
async function shop(browser, options = {}, before = null) {
  const context = await browser.newContext({ viewport: { width: 900, height: 600 }, ...options });
  const page = await context.newPage();
  page.setDefaultTimeout(software ? 60_000 : 20_000);
  const wrong = [];
  page.on("pageerror", (e) => wrong.push(`${e}`));
  page.on("console", (m) => { if (m.type() === "error") wrong.push(m.text()); });
  if (before) await page.addInitScript(before);
  await page.goto(address);
  const open = async () => {
    await until(page, "location.pathname === '/quiet' || getComputedStyle(document.querySelector('#shutter')).visibility === 'hidden'", 60_000);
    assert.equal(new URL(page.url()).pathname, "/", "this browser can't draw the shop here");
  };
  return { page, wrong, open, close: () => context.close() };
}
const put = async (page, words) => {
  await page.fill("#words", words);
  await page.click("#ask .line button");
};
/** Those of `which` that somebody with a pointer can't press, since something else is there. */
const covered = (page, which) => page.$$eval(which, (all) => all.filter((e) => {
  const b = e.getBoundingClientRect();
  return !e.contains(document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2));
}).map((e) => e.id || e.textContent));
const names = (page) => page.$$eval("#named button", (all) => all.map((b) => b.firstChild.textContent));

const TESTS = {
  async "a tape is found, turned, kept, and five like it are laid out"(browser) {
    const { page, wrong, open, close } = await shop(browser);
    await open();
    await until(page, "shop.ahead() !== null");
    await page.fill("#words", "kubrick");
    await until(page, "/tapes say that/.test(document.querySelector('#hint').textContent)");
    await put(page, "Jurassic Park");
    await until(page, "/with Sam Neill/.test(document.querySelector('.facts').textContent)");
    await page.click("#turn");
    await page.click("#keep");
    await until(page, "document.querySelector('#mine').textContent === 'Your pile (1)'");
    assert.deepEqual(await liked(), ["Jurassic Park"]);
    await put(page, "jurassic park");
    await until(page, "document.querySelector('#keep').textContent === 'On your pile'");
    await page.click("#alike");
    await until(page, "document.querySelectorAll('#named button').length === 5");
    // One of the five is taken up, and it goes back with the key.
    await page.click("#named button");
    assert.equal(await page.textContent("#card h2"), (await names(page))[0]);
    await page.keyboard.press("Escape");
    await until(page, "document.querySelector('#card').hidden");
    await put(page, "jurassic park");
    await until(page, "document.querySelector('#keep').textContent === 'On your pile'");
    await page.click("#keep");
    await until(page, "document.querySelector('#mine').hidden");
    assert.deepEqual(await liked(), []);
    assert.equal(asked, 0, "finding a tape asked the model");
    assert.deepEqual(wrong, []);
    await close();
  },
  async "a sentence is answered with its film, and what the model wrote is only words"(browser) {
    const { page, wrong, open, close } = await shop(browser);
    await open();
    const before = asked;
    await put(page, "something slow and quiet that is set a long way from home");
    await until(page, "/tokens, \\$/.test(document.querySelector('#cost').textContent)");
    assert.deepEqual(await names(page), ["Solaris"]);
    assert.match(await page.textContent("#said"), /<img src=x/);
    assert.equal(await page.$$eval("#slip img", (all) => all.length), 0);
    assert.equal(await page.title(), "Round the Clock Video");
    assert.equal(asked, before + 1);
    assert.deepEqual(wrong, []);
    await close();
  },
  async "a title that isn't here gets near names, and the model only when asked for"(browser) {
    const { page, wrong, open, close } = await shop(browser);
    await open();
    const before = asked;
    await put(page, "Heathers");
    await until(page, "document.querySelectorAll('#named button').length === 5");
    assert.equal(asked, before);
    await page.click("#cost button");
    await until(page, "/tokens, \\$/.test(document.querySelector('#cost').textContent)");
    assert.equal(asked, before + 1);
    assert.deepEqual(wrong, []);
    await close();
  },
  async "a name is found for nothing, however it is written and whoever has it"(browser) {
    const { page, wrong, open, close } = await shop(browser);
    await open();
    const before = asked;
    for (const [name, film] of [["J.J. Abrams", "Super 8"], ["jj abrams", "Star Trek"], ["Jean-Pierre Jeunet", "Amélie"], ["brad pitt", "Fight Club"], ["penelope cruz", "Volver"], ["the", ""]]) {
      await put(page, name);
      await until(page, `document.querySelector("#slip-title").textContent.endsWith(${JSON.stringify(`“${name}”`)})`);
      const found = await names(page);
      assert.ok(film === "" ? found.length === 8 : found.includes(film), `${name}: ${found}`);
    }
    await put(page, "wall e");
    assert.equal(await page.textContent("#card h2"), "WALL·E");
    // Pressed before the shop has looked: what it finds is said of nothing.
    await put(page, "Avatar");
    await pause(300);
    assert.match(await page.textContent("#hint"), /^Finding a tape is free/);
    assert.equal(asked, before, "a name asked the model");
    // It turns to the other side of the room for one, and the horse is for whoever spins it.
    await page.keyboard.press("Escape");
    await page.click("[data-by=year]");
    const across = await page.evaluate("fetch('/shelf').then((r) => r.json()).then((all) => { all.sort((a, b) => a.year - b.year); return [all[200], all[200 + (all.length >> 1)]].map((f) => f.id); })");
    for (const id of across) {
      await page.evaluate(`shop.find((f) => f.id === ${id})`);
      await until(page, "shop.speed !== 0");
      await until(page, "shop.speed === 0 || shop.clerk.mood === 'shocked'");
      assert.notEqual(await page.evaluate("shop.clerk.mood"), "shocked", "it found the horse by itself");
    }
    assert.deepEqual(wrong, []);
    await close();
  },
  async "an answer is stopped by nothing but its reader, and what there is of it stays"(browser) {
    const { page, wrong, open, close } = await shop(browser);
    await open();
    const before = asked;
    // Pressed twice, it is asked once; and with a tape in your hand it goes on.
    await page.fill("#words", "tell me slowly of something quiet");
    await page.dblclick("#ask .line button");
    await until(page, "/Slow and quiet/.test(document.querySelector('#said').textContent)");
    await put(page, "Jurassic Park");
    await page.route("**/liked", (route) => route.fulfill({ status: 500, body: "something went wrong here" }));
    await page.click("#keep");
    await until(page, "/something went wrong here/.test(document.querySelector('#hint').textContent)");
    await page.unroute("**/liked");
    await until(page, "/tokens, \\$/.test(document.querySelector('#cost').textContent)");
    await until(page, "/has an answer for you/.test(document.querySelector('#hint').textContent)");
    await page.click("#back");
    assert.deepEqual(await names(page), ["Solaris"]);
    assert.match(await page.textContent("#said"), /Enjoy\.$/);
    assert.deepEqual([asked, left], [before + 1, 0]);
    // One that breaks off, behind a tape.
    await put(page, "tell me slowly the half of it");
    await until(page, "/half of it/.test(document.querySelector('#slip-title').textContent)");
    await until(page, "document.querySelectorAll('#named button').length === 1");
    await put(page, "Jurassic Park");
    await until(page, "document.querySelector('#doing').classList.contains('wrong')");
    await until(page, "/stopped halfway/.test(document.querySelector('#hint').textContent)");
    await page.click("#back");
    assert.deepEqual(await names(page), ["Solaris"]);
    assert.match(await page.textContent("#said"), /^Slow and quiet: Solaris/);
    // Torn off while the clerk thinks: he stops, and so does the model.
    await put(page, "tell me slowly of something else");
    await until(page, "/something else/.test(document.querySelector('#slip-title').textContent)");
    await until(page, "/Slow and quiet/.test(document.querySelector('#said').textContent)");
    await page.click("#tear");
    assert.notEqual(await page.evaluate("shop.clerk.mood"), "looking");
    await until(page, "document.querySelector('#slip').hidden");
    // What was looked up before is no longer wanted once something else is asked for.
    const now = asked;
    // The first is held until the second is on the counter, however slow the machine.
    let release;
    const held = new Promise((ok) => { release = ok; });
    await page.route("**/films?like=*", async (route) => { await held; await route.continue(); });
    await put(page, "Heathers please, or whatever is like it");
    await put(page, "Avatar");
    await until(page, "document.querySelector('#card h2').textContent === 'Avatar'");
    release();
    await pause(900);
    assert.equal(await page.textContent("#card h2"), "Avatar");
    assert.equal(asked, now);
    assert.equal(left, 1);
    assert.deepEqual(wrong.filter((w) => !/500/.test(w)), []);
    await close();
  },
  async "the button that shouldn't be pressed can be made up for"(browser) {
    const { page, wrong, open, close } = await shop(browser);
    await open();
    await page.click("#dont");
    assert.equal(await page.evaluate("shop.fallen"), true);
    assert.equal(await page.textContent("#since"), "You did, today");
    await until(page, "document.querySelector('#dont').textContent === 'Tidy up'");
    await page.click("#dont");
    assert.equal(await page.evaluate("shop.fallen"), false);
    for (const by of ["year", "rating", "director", "color", "kind"]) await page.click(`[data-by=${by}]`);
    await page.click("#lights");
    await page.click("#sound");
    await page.click("#lights");
    await page.fill("#rewind", "1950");
    assert.equal(await page.textContent("#counter"), "1950");
    assert.deepEqual(wrong, []);
    await close();
  },
  async "it works from the keyboard, and stands still for whoever asks for that"(browser) {
    const { page, wrong, open, close } = await shop(browser, { reducedMotion: "reduce" });
    await open();
    await page.focus("#room");
    // One press is one step, and no more comes of it.
    const [from, ahead] = [await page.evaluate("shop.ahead().id"), () => page.evaluate("shop.ahead().id")];
    await page.keyboard.press("ArrowRight");
    await until(page, `shop.ahead().id !== ${from}`);
    const there = await ahead();
    await pause(700);
    assert.equal(await ahead(), there);
    // The keys go with the tape, and come back.
    const focused = () => page.evaluate("document.activeElement.id");
    await page.keyboard.press("Enter");
    await until(page, "!document.querySelector('#card').hidden");
    assert.equal(await focused(), "alike");
    await page.keyboard.press("Escape");
    await until(page, "document.querySelector('#card').hidden");
    assert.equal(await focused(), "room");
    await page.keyboard.press("Enter");
    await page.keyboard.press("Enter");
    await until(page, "document.querySelectorAll('#named button').length === 5");
    assert.equal(await page.evaluate("document.activeElement === document.querySelector('#named button')"), true);
    await page.focus("#tear");
    await page.keyboard.press("Enter");
    assert.equal(await focused(), "room");
    // What the browser does with these is the browser's.
    await page.evaluate("globalThis.taken = []; addEventListener('keydown', (e) => { taken.push(e.defaultPrevented); e.preventDefault(); })");
    for (const key of ["Control+-", "Alt+ArrowLeft", "-"]) await page.keyboard.press(key);
    assert.deepEqual(await page.evaluate("taken.filter((_, i) => i !== 0 && i !== 2)"), [false, false, true]);
    // On the floor at once, and nothing shakes.
    await page.click("#dont");
    await pause(software ? 3000 : 600);
    const look = () => page.screenshot({ clip: { x: 300, y: 170, width: 300, height: 200 } });
    // A machine that can't keep up draws with fewer pixels, which changes the picture and moves
    // nothing: two pictures of one size are what is compared.
    const wide = () => page.evaluate("document.querySelector('#room').width");
    for (let size = null; size !== (size = await wide());) {
      await pause(software ? 500 : 50);
      const seen = await look();
      await pause(150);
      const again = await look();
      if (size === await wide()) assert.ok(seen.equals(again), "it moved");
    }
    assert.deepEqual(wrong, []);
    await close();
  },
  async "everything can be pressed on a phone held sideways"(browser) {
    for (const [width, height] of [[844, 390], [667, 375], [1024, 500]]) {
      const { page, wrong, open, close } = await shop(browser, { viewport: { width, height } });
      await open();
      await put(page, "Jurassic Park");
      await until(page, "/with Sam Neill/.test(document.querySelector('.facts').textContent)");
      assert.deepEqual(await covered(page, "#card button, #words, #ask .line button"), []);
      await page.click("#keep");
      // Its own list, with a tape in the hand.
      await put(page, "Jurassic Park");
      await until(page, "!document.querySelector('#mine').hidden");
      await page.click("#mine");
      assert.deepEqual(await names(page), ["Jurassic Park"]);
      await pause(900); // it comes up out of the counter
      assert.deepEqual(await covered(page, "#named button, #tear, #mine"), []);
      await page.click("#named button");
      await page.click("#keep");
      await until(page, "document.querySelector('#mine').hidden");
      assert.deepEqual(wrong, []);
      await close();
    }
  },
  async "nothing is off the side of a phone"(browser) {
    const { page, wrong, open, close } = await shop(browser, { viewport: { width: 360, height: 700 } });
    await open();
    await put(page, "Jurassic Park");
    await until(page, "!document.querySelector('#card').hidden");
    const off = await page.$$eval("button, input, a, h2", (all) => all.filter((e) => {
      const b = e.getBoundingClientRect();
      return b.width > 0 && !e.closest("#orders, #shutter") && (b.left < -1 || b.right > innerWidth + 1 || b.bottom > innerHeight + 1);
    }).map((e) => e.id || e.textContent));
    assert.deepEqual(off, []);
    assert.equal(await page.evaluate("document.documentElement.scrollWidth"), 360);
    assert.deepEqual(wrong, []);
    await close();
  },
  async "a browser that can't draw it gets the quiet page, which works"(browser) {
    const { page, close } = await shop(browser, {}, () => { HTMLCanvasElement.prototype.getContext = () => null; });
    await page.waitForURL("**/quiet", { timeout: 30_000 });
    await page.fill("#words", "Inception");
    await page.keyboard.press("Enter");
    await until(page, "/five films like it/.test(document.querySelector('#answer').textContent)");
    await close();
  },
};

let failed = 0;
try {
  for (const name of browsers.split(",")) {
    // A machine of GitHub's has no graphics card, and draws in software; a Mac has one.
    // Firefox draws in software only when told that it may.
    const how = software ? ["--enable-unsafe-swiftshader"] : ["--enable-gpu", "--use-angle=metal"];
    asked = left = 0;
    const browser = await playwright[name].launch(name === "chromium" ? { args: how } : { firefoxUserPrefs: { "webgl.force-enabled": true, "webgl.forbid-software": false } });
    for (const [what, test] of Object.entries(TESTS).filter((_, i) => i % shares === share - 1)) {
      const began = Date.now();
      try {
        await test(browser);
        console.log(`ok   ${name}: ${what} (${Date.now() - began} ms)`);
      } catch (e) {
        failed++;
        console.log(`FAIL ${name}: ${what}\n${e.stack}`);
      }
    }
    await browser.close();
  }
} finally {
  app.kill();
  model.close();
  await new Promise((ok) => (app.exitCode === null && app.signalCode === null ? app.once("exit", ok) : ok()));
  rmSync(folder, { recursive: true, force: true });
}
if (failed) { console.log(log.slice(-2000)); process.exit(1); }
