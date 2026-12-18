// Starts a program that serves as a command (everything after `--`), sends it the requests
// of `serve-requests.mjs`, and stops it as a terminal's Ctrl-C does: an interrupt to the
// whole group. With `parent` before the `--`, it ends the command alone instead, as a
// `kill` does, and what the command started has to stop by itself. Prints what came back,
// what the program printed and how it ended.
import { spawn } from "node:child_process";
import { names, requests } from "./serve-requests.mjs";

const at = process.argv.indexOf("--");
const [command, ...args] = process.argv.slice(at + 1);
const child = spawn(command, args, { stdio: ["ignore", "pipe", "pipe"], detached: true });
let out = "";
let err = "";
child.stdout.on("data", (d) => (out += d));
const closed = new Promise((resolve) => child.stdout.on("close", resolve));
const ended = new Promise((resolve) => child.on("exit", (code, signal) => resolve(code ?? signal)));
const port = await new Promise((resolve, reject) => {
  child.stderr.on("data", (d) => {
    err += d;
    const found = /"event":"http\.listening".*?"port":(\d+)/.exec(err);
    if (found) resolve(Number(found[1]));
  });
  ended.then((how) => reject(new Error(`it ended before it listened (${how}): ${err}${out}`)));
});
for (const line of await requests(`http://127.0.0.1:${port}`)) console.log(line);
for (const line of await names(port)) console.log(line);
if (process.argv.slice(2, at).includes("parent")) process.kill(child.pid, "SIGTERM");
else process.kill(-child.pid, "SIGINT");
const how = await ended;
await closed;
console.log(`ended: ${how}`);
console.log(`printed: ${out.trim().split("\n").join(" | ")}`);
const records = err.trim().split("\n").filter((l) => l.startsWith("{")).map((l) => JSON.parse(l));
// A streamed answer cut off halfway (decision 0083) has Deno and Bun each say so, in its own
// words around the loader's reason (Bun, on CI, as an annotation with its colon escaped);
// Node says nothing. The record says it on every host.
const CUT = "a streamed answer was cut off";
const other = err.trim().split("\n").filter((l) => l !== "" && !l.startsWith("{") && !l.includes(CUT));
console.log(`a line for each request: ${records.filter((r) => r.event === "http.request").length}`);
if (other.length > 0) console.log(`stderr: ${other.join(" | ")}`);
