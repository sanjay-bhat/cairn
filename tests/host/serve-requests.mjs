// What the serving tests send a program built from `serve.crn`, and what came back, a line
// each: the status, the headers the host and the handler are held to, and the body.
export async function requests(base) {
  const lines = [];
  const show = async (label, path, init) => {
    const r = await fetch(base + path, init);
    const head = ["content-type", "cache-control", "vary", "location", "x-a", "x-bad", "set-cookie"]
      .map((h) => (r.headers.get(h) === null ? null : `${h}: ${r.headers.get(h)}`))
      .filter(Boolean)
      .join("; ");
    const body = (await r.text()).replace(/"requestId":"[^"]+"/, '"requestId":"ID"');
    lines.push(`${label}: ${r.status} [${head}] ${body}`);
    return r;
  };
  const json = { "content-type": "application/json" };
  await show("hello", "/hello?name=caf%C3%A9+au+lait");
  await show("order", "/orders", { method: "POST", headers: json, body: '{"sku":"pen","qty":2}' });
  await show("order, wrong type", "/orders", { method: "POST", headers: json, body: '{"sku":"pen","qty":"two"}' });
  await show("order, a property too many", "/orders", { method: "POST", headers: json, body: '{"sku":"pen","qty":2,"free":true}' });
  await show("order, a key twice", "/orders", { method: "POST", headers: json, body: '{"sku":"pen","qty":2,"qty":900}' });
  // What a page on another site can make a browser send unasked is refused before the handler.
  await show("a form's POST", "/orders", { method: "POST", headers: { "content-type": "text/plain" }, body: '{"sku":"pen","qty":2}' });
  await show("a POST with a header of its own", "/orders", { method: "POST", headers: { "content-type": "text/plain", "x-csrf": "1" }, body: "{}" });
  await show("public", "/prices");
  await show("public, but it asked who", "/me", { headers: { authorization: "Bearer abc" } });
  await show("vary", "/lang", { headers: { "accept-language": "fr" } });
  // A header that would start another header is dropped, and the host's own stay its own.
  await show("headers", "/split");
  await show("missing", "/nowhere");
  await show("head", "/hello", { method: "HEAD" });
  await show("too large", "/orders", { method: "POST", headers: json, body: "x".repeat(1048577) });
  // Bytes in and out (decision 0082): a body whose type isn't text reaches the handler as
  // it was sent; one sent as text still has to be UTF-8.
  const png = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x00, 0xff, 0x10]);
  const flipped = await fetch(base + "/flip", { method: "POST", headers: { "content-type": "image/png" }, body: png });
  const back = Buffer.from(await flipped.arrayBuffer()).toString("hex");
  lines.push(`bytes in, bytes out: ${flipped.status} [content-type: ${flipped.headers.get("content-type")}; x-count: ${flipped.headers.get("x-count")}] ${back}`);
  const octets = { "content-type": "application/octet-stream" };
  await show("bytes, read as text", "/describe", { method: "POST", headers: octets, body: new Uint8Array([0x68, 0x69, 0xff, 0x21]) });
  await show("text that isn't UTF-8", "/describe", { method: "POST", headers: { "content-type": "text/plain", "x-csrf": "1" }, body: new Uint8Array([0x68, 0xff]) });
  await show("JSON that isn't UTF-8", "/orders", { method: "POST", headers: json, body: new Uint8Array([0x7b, 0xff, 0x7d]) });
  // Streamed answers (decision 0083): each item as it is made, not all at the end; the
  // events format with line breaks it can't be forged by; bytes; a `HEAD` that never
  // starts the stream; and a panic halfway, which the reader sees as a failure.
  const streamed = await fetch(base + "/lines");
  const reader = streamed.body.getReader();
  const began = performance.now();
  let text = "";
  let first = null;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    first ??= performance.now() - began;
    text += new TextDecoder().decode(value);
  }
  const all = performance.now() - began;
  lines.push(`lines: ${streamed.status} [content-type: ${streamed.headers.get("content-type")}] ${JSON.stringify(text)}, the first before the rest: ${first < all - 200}`);
  const events = await fetch(base + "/events");
  lines.push(`events: ${events.status} [content-type: ${events.headers.get("content-type")}; cache-control: ${events.headers.get("cache-control")}; x-accel-buffering: ${events.headers.get("x-accel-buffering")}] ${JSON.stringify(await events.text())}`);
  const chunks = await fetch(base + "/chunks");
  lines.push(`chunks: ${chunks.status} [content-type: ${chunks.headers.get("content-type")}] ${Array.from(new Uint8Array(await chunks.arrayBuffer()), (b) => b.toString(16).padStart(2, "0")).join("")}`);
  await show("a stream's head", "/lines", { method: "HEAD" });
  const breaks = await fetch(base + "/breaks");
  const failed = await breaks.text().then((t) => `ended as if whole, with ${JSON.stringify(t)}`, () => "a failure");
  lines.push(`a panic halfway: ${breaks.status}, and the reader saw ${failed}`);
  const boom = await show("panic", "/boom");
  lines.push(`the panic's id is on the response: ${/^[0-9a-f]{8}-\d+$/.test(boom.headers.get("x-request-id") ?? "")}`);
  await show("after the panic", "/hello");
  return lines;
}

// What a server the loader listens for itself answers to (the security audit of Phase 4,
// 4-2): this machine's own names at its own port, and not a name a page made point here
// (DNS rebinding), nor a change sent from another site's page. `fetch` won't send another
// `Host`, so these go by `node:http`. Each line starts `names, `: a worker, handed its
// requests, has its platform decide, and isn't held to them.
export async function names(port) {
  const http = await import("node:http");
  const send = (path, method, headers, body) =>
    new Promise((resolve, reject) => {
      const req = http.request({ host: "127.0.0.1", port, path, method, headers }, (res) => {
        let text = "";
        res.setEncoding("utf8");
        res.on("data", (d) => (text += d));
        res.on("end", () => resolve(`${res.statusCode} ${text.replace(/"requestId":"[^"]+"/, '"requestId":"ID"')}`));
      });
      req.on("error", reject);
      req.end(body);
    });
  const json = { "content-type": "application/json" };
  const order = '{"sku":"pen","qty":2}';
  const lines = [];
  for (const [label, path, method, headers, body] of [
    ["a page's name made to point here", "/hello", "GET", { host: `attacker.example:${port}` }],
    ["a page's name, sending a change", "/orders", "POST", { host: `attacker.example:${port}`, origin: `http://attacker.example:${port}`, ...json }, order],
    ["this machine, at another port", "/hello", "GET", { host: "127.0.0.1:1" }],
    ["a name with no port, so port 80", "/hello", "GET", { host: "localhost" }],
    ["localhost", "/hello", "GET", { host: `localhost:${port}` }],
    ["a name under .localhost", "/hello", "GET", { host: `app.localhost:${port}` }],
    ["[::1]", "/hello", "GET", { host: `[::1]:${port}` }],
    ["a change from another site's page", "/orders", "POST", { host: `127.0.0.1:${port}`, origin: "http://evil.example", ...json }, order],
    ["a change from a page with no origin", "/orders", "POST", { host: `127.0.0.1:${port}`, origin: "null", ...json }, order],
    ["a change from its own page", "/orders", "POST", { host: `127.0.0.1:${port}`, origin: `http://127.0.0.1:${port}`, ...json }, order],
    ["a read from another site's page", "/hello", "GET", { host: `127.0.0.1:${port}`, origin: "http://evil.example" }],
    // A form's `POST` carrying credentials a browser remembers and sends unasked (4-8).
    ["a form's POST with Digest credentials", "/orders", "POST", { host: `127.0.0.1:${port}`, "content-type": "text/plain", authorization: 'Digest username="u"' }, order],
    ["a form's POST with a Bearer token", "/orders", "POST", { host: `127.0.0.1:${port}`, "content-type": "text/plain", authorization: "Bearer abc" }, order],
  ]) lines.push(`names, ${label}: ${await send(path, method, headers, body)}`);
  return lines;
}
