// Drives `dom.crn` in a page: run by `scripts/test-hosts.mjs` beside the program, with
// `lines`, what it has printed so far, and `main`, the call that runs it. Each step waits
// for the program to say it listens, then a moment more, since it listens from its next ask.
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const until = async (said) => {
  for (let i = 0; i < 500; i++) {
    if (lines.join("").includes(`${said}\n`)) return sleep(30);
    await sleep(10);
  }
  throw new Error(`the program never said \`${said}\``);
};
const form = await (async () => {
  await until("listening for clicks");
  return document.querySelector("form");
})();
const field = form.querySelector("input");
const button = form.querySelector("button");
button.dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey: true }));
await until("listening for inputs");
field.value = "start";
field.dispatchEvent(new Event("input", { bubbles: true }));
await sleep(30);
// 300 at once, while the loop is busy with the first: 256 wait, and the oldest go.
for (let i = 0; i < 300; i++) {
  field.value = `i${i}`;
  field.dispatchEvent(new Event("input", { bubbles: true }));
}
await until("listening for submits");
field.value = "hello";
form.requestSubmit();
await until("listening for keys");
const press = (key) => {
  const e = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
  field.dispatchEvent(e);
  return e.defaultPrevented;
};
const passed = !press("a");
const kept = press("Enter");
press("Escape");
await main;
// Every listener a loop added comes off when the loop is left: the harness counts them, and
// says how many are left once the program has ended.
lines.push(`driver: "a" passed ${passed}, "Enter" kept ${kept}, still on the page ${location.pathname.endsWith("index.html")}, nothing ran ${window.ran === undefined}, the page's addresses its own ${document.baseURI === location.href}\n`);
