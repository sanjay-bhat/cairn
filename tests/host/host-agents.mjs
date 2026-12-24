// The host's half of `host-agents.crn`: what a host gave `fetch` to connect with is kept, and
// a name is still kept from private addresses wherever the host doesn't resolve it itself
// (the review of 24 December 2026: a proxy was gone round in silence, and so was the check).
import dns from "node:dns";
import { createServer } from "node:http";
import { connect as tcp } from "node:net";

const server = createServer((q, r) => r.end(`answered ${q.headers["x-by"] ?? "directly"}`));
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const { port } = server.address();
dns.lookup = (name, options, done) => queueMicrotask(() => done(null, [{ address: "127.0.0.1", family: 4 }]));

await (await fetch(`http://127.0.0.1:${port}/`)).text();
const at = (n) => Symbol.for(`undici.globalDispatcher.${n}`);
const newer = parseInt(process.versions.undici, 10) >= 8;
const own = at(newer ? 2 : 1);
const first = globalThis[own];
const Agent = first.constructor;

const { instantiate } = await import("./host-agents.mjs.loader.mjs");
const made = await instantiate({ grant: ["Net", `Net(127.0.0.1:${port})`] });
const ask = async (what) => {
  const got = [];
  for (const host of ["127.0.0.1", "inside.example"]) got.push(`${host}: ${(await made.functions.Read(`http://${host}:${port}/`)).replaceAll(String(port), "PORT")}`);
  console.log(`${what}\n  ${got.join("\n  ")}`);
};
const by = (who) => (dispatch) => (options, handler) => dispatch({ ...options, headers: { ...options.headers, "x-by": who } }, handler);
// Says who sent it, as a proxy's agent would do its own connecting.
class ProxyAgent extends Agent {
  dispatch(options, handler) {
    return super.dispatch({ ...options, headers: { ...options.headers, "x-by": "by the host's proxy" } }, handler);
  }
}
let reached = 0;
const connector = (options, done) => {
  reached++;
  const socket = tcp(port, "127.0.0.1", () => done(null, socket));
};

await ask("Node's own agent");
globalThis[own] = new ProxyAgent();
await ask("a proxy");
globalThis[own] = new Agent().compose(by("through the host's interceptor"));
await ask("an interceptor");
globalThis[own] = new Agent({ connect: connector });
await ask("a connector");
console.log(`  the host's connector was used: ${reached > 0}`);
let looked = 0;
const lookup = (name, options, done) => {
  looked++;
  done(null, "127.0.0.1", 4);
};
globalThis[own] = new Agent({ connect: { lookup } });
await ask("a lookup of the host's");
console.log(`  the host's lookup was asked: ${looked > 0}`);
globalThis[own] = new Agent({ factory: (origin, options) => new ProxyAgent(options) });
await ask("a factory");
// Nothing of this one connects in its own way, so names are still ours to check, and the rest
// of it is kept: a header limit this small ends every answer.
globalThis[own] = new Agent({ maxHeaderSize: 20, connect: { keepAlive: true } });
await ask("limits");
// npm's `undici` 8 on an older Node puts a wrapper where `fetch` looks, and the agent beside
// it; on a newer one the wrapper is in the place `fetch` doesn't look.
class Dispatcher1Wrapper extends ProxyAgent {
  constructor(inner) {
    super();
    this.inner = inner;
  }
  dispatch(options, handler) {
    return this.inner.dispatch(options, handler);
  }
}
const both = (agent) => {
  globalThis[at(2)] = agent;
  globalThis[at(1)] = new Dispatcher1Wrapper(agent);
};
both(new Agent());
await ask("a wrapped agent");
both(new ProxyAgent());
await ask("a wrapped proxy");
globalThis[own] = first;
await ask("Node's own again");
server.closeAllConnections?.();
process.exit(0);
