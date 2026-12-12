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
  const boom = await show("panic", "/boom");
  lines.push(`the panic's id is on the response: ${/^[0-9a-f]{8}-\d+$/.test(boom.headers.get("x-request-id") ?? "")}`);
  await show("after the panic", "/hello");
  return lines;
}
