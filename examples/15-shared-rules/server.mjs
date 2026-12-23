// The server's side: the order that arrives is asked the same rules again, since a browser
// can be made to send anything. `npx --no-install cairn build src/order.crn` writes the module and
// its loader beside this file. A value of the wrong shape (a `Qty` that is text, a line
// with no `Item`) is refused by the function itself, which names where it was wrong.
import { createServer } from "node:http";
import { fileURLToPath } from "node:url";
import { instantiate } from "./shared-rules.mjs";

const { functions } = await instantiate();
const { Problems, Total } = functions;

/** Answers a request: `POST /order` with an order as JSON. A web `Request` in, a `Response` out. */
export async function handle(request) {
  if (request.method !== "POST" || new URL(request.url).pathname !== "/order") {
    return new Response("not found", { status: 404 });
  }
  let order;
  try {
    order = await request.json();
  } catch {
    return Response.json({ problems: ["the order isn't JSON"] }, { status: 400 });
  }
  let problems;
  try {
    problems = Problems(order);
  } catch (e) {
    return Response.json({ problems: [e.message] }, { status: 400 });
  }
  if (problems.length > 0) return Response.json({ problems }, { status: 422 });
  return Response.json({ total: Total(order) });
}

// `node server.mjs`: listen on 127.0.0.1:8787, where the form's dev server sends `/order`.
if (process.argv[1] === fileURLToPath(import.meta.url)) {
  createServer(async (req, res) => {
    // A request this can't read (a body cut short, a `TRACE`, a host that isn't one) is
    // answered, or let go if its connection is gone, never thrown: an exception here would
    // stop the server for everyone.
    let answer;
    try {
      const chunks = [];
      for await (const c of req) chunks.push(c);
      const body = ["GET", "HEAD"].includes(req.method) ? undefined : Buffer.concat(chunks);
      answer = await handle(new Request(`http://${req.headers.host}${req.url}`, { method: req.method, headers: req.headers, body }));
    } catch {
      answer = Response.json({ problems: ["that request can't be read"] }, { status: 400 });
    }
    if (res.destroyed) return;
    res.writeHead(answer.status, Object.fromEntries(answer.headers));
    res.end(Buffer.from(await answer.arrayBuffer()));
  }).listen(8787, "127.0.0.1", () => console.log("the order server is on http://127.0.0.1:8787"));
}
