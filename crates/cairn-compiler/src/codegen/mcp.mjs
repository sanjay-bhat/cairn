// @region mcp: left out of a module that binds none of `cairn:mcp`.
// What `Std.Mcp` is written over (decision 0127): the Model Context Protocol, for a program
// whose tools any agent may call. A message comes as the body of a request and goes back as
// the body of its answer (the protocol's Streamable HTTP). Nothing is kept from one message
// to the next: no session, and nothing sent that wasn't asked for. That is all a server of
// tools needs, in each of the protocol's two forms: the one that opens with `initialize`,
// and the one where each request says its own revision.
//
// A message may also come as a line of the program's own input, its answer going back as a
// line of its output (`mcpLines`): most agents on someone's own machine start a server so.
//
// Which tool runs, on which arguments, is read here. Whether the arguments fit, and the
// running, are the program's. So is who may ask: this knows only what was sent.

const MCP_MODERN = "2026-07-28";
const MCP_LEGACY = ["2025-11-25", "2025-06-18", "2025-03-26"];
const MCP_META = "io.modelcontextprotocol/";
// How long a client may go on with a list of tools it has, in milliseconds.
const MCP_KEEPS = 60_000;

// JSON whose numbers keep every digit: an id, or a tool's argument, may be past 2^53.
const mcpExact = (text) =>
  JSON.parse(text, (_, value, at) => (typeof value === "number" && at?.source !== undefined && String(value) !== at.source && JSON.rawJSON !== undefined ? JSON.rawJSON(at.source) : value));
const mcpTry = (text) => {
  try {
    return mcpExact(text);
  } catch {
    return undefined;
  }
};
const mcpIs = (v) => typeof v === "object" && v !== null && !Array.isArray(v) && !JSON.isRawJSON?.(v);
const mcpGet = (v, name) => (mcpIs(v) && Object.hasOwn(v, name) ? v[name] : undefined);
// A header's value where it couldn't be written plainly: `=?base64?...?=`, of UTF-8.
const mcpPlain = (value) => {
  const at = /^=\?base64\?([A-Za-z0-9+/]*={0,2})\?=$/i.exec(value);
  if (at === null) return value;
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(Uint8Array.from(atob(at[1]), (c) => c.charCodeAt(0)));
  } catch {
    return value;
  }
};

/**
 * What to do about a message, over the records of `std/mcp.crn`, whose names these are. `sent`
 * is an `McpSent`: the text, and the request's `Content-Type`, `MCP-Protocol-Version`,
 * `Mcp-Method` and `Mcp-Name`, each `""` where there is none. `tools` are `McpTool`s and
 * `server` an `McpServer`. It gives an `McpMade`: a status and an answer, or, for a tool to
 * run, the status 0, the tool, its input, and an `Answer` that is for `mcpGave`.
 */
export const mcpRead = (sent, tools, server) => {
  let id = null;
  const says = (status, message) => ({ Status: status, Answer: message === undefined ? "" : JSON.stringify({ jsonrpc: "2.0", id, ...message }), Tool: "", Input: "" });
  const wrong = (status, code, message, data) => says(status, { error: { code, message, ...(data === undefined ? {} : { data }) } });

  if (!/^application\/(?:[\w.-]+\+)?json$/i.test(sent.Type.split(";")[0].trim())) return wrong(415, -32600, "a message is sent as `application/json`");
  let message;
  try {
    message = mcpExact(sent.Body);
  } catch {
    return wrong(400, -32700, "the message isn't JSON");
  }
  if (Array.isArray(message)) return wrong(400, -32600, "one message at a time: this server takes no batches");
  const method = mcpGet(message, "method");
  if (mcpGet(message, "jsonrpc") !== "2.0") return wrong(400, -32600, "the message isn't JSON-RPC 2.0");
  // Told of something, or answered: there is nothing to say, and nothing here to do.
  if (!Object.hasOwn(message, "id") || (method === undefined && (Object.hasOwn(message, "result") || Object.hasOwn(message, "error")))) return says(202);
  if (typeof message.id !== "string" && !/^-?\d+$/.test(JSON.stringify(message.id))) return wrong(400, -32600, "a request's `id` is text or a whole number");
  id = message.id;
  if (typeof method !== "string") return wrong(400, -32600, "the request has no `method`");
  const params = mcpGet(message, "params") ?? {};
  if (!mcpIs(params)) return wrong(400, -32602, "`params` has to be an object");

  // The form the request is in: one that names its revision itself is the newer.
  const meta = mcpGet(params, "_meta");
  const asked = mcpGet(meta, `${MCP_META}protocolVersion`);
  const modern = asked !== undefined || method === "server/discover" || sent.Version === MCP_MODERN;
  if (modern) {
    if (asked === undefined) return wrong(400, -32602, `the request's \`_meta\` has no \`${MCP_META}protocolVersion\``);
    if (asked !== MCP_MODERN) return wrong(400, -32022, "Unsupported protocol version", { supported: [MCP_MODERN], requested: asked });
    if (!mcpIs(mcpGet(meta, `${MCP_META}clientCapabilities`))) return wrong(400, -32602, `the request's \`_meta\` has no \`${MCP_META}clientCapabilities\``);
    // Whatever stands between may go by the headers, so they may not say otherwise.
    const named = method === "tools/call" ? mcpGet(params, "name") : undefined;
    for (const [header, given, body] of [["MCP-Protocol-Version", mcpPlain(sent.Version), asked], ["Mcp-Method", mcpPlain(sent.Method), method], ...(typeof named === "string" ? [["Mcp-Name", mcpPlain(sent.Name), named]] : [])]) {
      if (given !== body) return wrong(400, -32020, given === "" ? `the request has no \`${header}\` header` : `the \`${header}\` header isn't what the message says`);
    }
  } else if (sent.Version !== "" && !MCP_LEGACY.includes(sent.Version)) {
    return wrong(400, -32022, "Unsupported protocol version", { supported: [MCP_MODERN, ...MCP_LEGACY], requested: sent.Version });
  }

  const gives = (result) => says(200, { result: { ...(modern ? { resultType: "complete" } : {}), ...result } });
  const kept = modern ? { ttlMs: MCP_KEEPS, cacheScope: "private" } : {};
  const who = { name: server.Name, version: server.Version };
  const about = server.About === "" ? {} : { instructions: server.About };
  if (method === "ping") return gives({});
  if (method === "initialize" && !modern) {
    const wants = mcpGet(params, "protocolVersion");
    return gives({ protocolVersion: MCP_LEGACY.includes(wants) ? wants : MCP_LEGACY[0], capabilities: { tools: {} }, serverInfo: who, ...about });
  }
  if (method === "server/discover") {
    return gives({ supportedVersions: [MCP_MODERN], capabilities: { tools: {} }, ...about, ...kept, _meta: { [`${MCP_META}serverInfo`]: who } });
  }
  if (method === "tools/list") {
    if (mcpGet(params, "cursor") !== undefined) return wrong(200, -32602, "there are no more tools: the first answer has them all");
    return gives({
      tools: tools.map((t) => ({
        name: t.Name,
        ...(t.About === "" ? {} : { description: t.About }),
        inputSchema: JSON.parse(t.Schema),
        annotations: { readOnlyHint: !t.Changes, openWorldHint: t.Outside },
      })),
      ...kept,
    });
  }
  if (method === "tools/call") {
    const name = mcpGet(params, "name");
    if (typeof name !== "string") return wrong(200, -32602, "`tools/call` needs the tool's `name`");
    if (!tools.some((t) => t.Name === name)) return wrong(200, -32602, `Unknown tool: ${name}`);
    const input = mcpGet(params, "arguments") ?? {};
    if (!mcpIs(input)) return wrong(200, -32602, "`arguments` has to be an object");
    return { Status: 0, Answer: JSON.stringify({ id, modern }), Tool: name, Input: JSON.stringify(input) };
  }
  // In the older form a 404 says that the session is over.
  return wrong(modern ? 404 : 200, -32601, `\`${method}\` isn't something this server does: it has tools only`);
};

/** The answer to a call, whose `asked` is what `mcpRead` gave: what the tool said, or why not. */
export const mcpGave = (asked, text, failed) => {
  const { id, modern } = mcpExact(asked);
  return JSON.stringify({ jsonrpc: "2.0", id, result: { ...(modern ? { resultType: "complete" } : {}), content: [{ type: "text", text }], isError: failed } });
};

// What the model reads of a tool that broke. The panic itself is in the log.
const MCP_BROKE = "the tool broke before it answered, so what it was doing may have been done";

// A message as the request it would have come in, with the headers that say what is in it.
const mcpRequest = (line) => {
  const headers = { "content-type": "application/json" };
  const message = mcpTry(line);
  const params = mcpGet(message, "params");
  const says = { "mcp-protocol-version": mcpGet(mcpGet(params, "_meta"), `${MCP_META}protocolVersion`), "mcp-method": mcpGet(message, "method"), "mcp-name": mcpGet(params, "name") };
  for (const [name, value] of Object.entries(says)) {
    if (typeof value === "string") headers[name] = /^[\w./-]+$/.test(value) ? value : `=?base64?${btoa(Array.from(new TextEncoder().encode(value), (b) => String.fromCharCode(b)).join(""))}?=`;
  }
  return { id: mcpGet(message, "id"), request: new Request("http://127.0.0.1/", { method: "POST", headers, body: line }) };
};

/**
 * Serves over the program's own input and output: a message a line each way. `web` answers a
 * `Request`, `lines` is what `mcpAlone` gave, no more than `most` are under way at once, and
 * `stop` is called when the input ends, since whoever started the program has gone.
 */
export const mcpLines = (web, { input, write }, most, stop) => {
  let going = true;
  const under = new Set();
  const one = async (line) => {
    const { id, request } = mcpRequest(line);
    let said = "";
    let status = 500;
    try {
      const response = await web(request);
      status = response.status;
      said = await response.text();
    } catch {
      // Said below, as an answer that isn't a message is.
    }
    // One message, on one line: between its parts a message may have any space.
    if (mcpGet(mcpTry(said), "jsonrpc") === "2.0") return write(said.replace(/[\r\n]+/g, " "));
    if (id !== undefined) write(JSON.stringify({ jsonrpc: "2.0", id, error: { code: -32603, message: `the program answered ${status}, and not with a message` } }));
  };
  const take = async (line) => {
    if (line.trim() === "") return;
    while (under.size >= most) await Promise.race(under);
    if (!going) return;
    const answering = one(line).finally(() => under.delete(answering));
    under.add(answering);
  };
  const reading = async () => {
    const text = new TextDecoder();
    let rest = "";
    // Lines end with a line feed and nothing else: a message may hold any other character
    // that some readers end a line at.
    for await (const some of input) {
      const lines = (rest + text.decode(some, { stream: true })).split("\n");
      rest = lines.pop();
      for (const line of lines) await take(line);
    }
    await take(rest);
    // The last ones are answered before the program is told to stop.
    await Promise.all(under);
  };
  reading().catch(() => {}).then(stop);
  return {
    close: () => {
      going = false;
      input.destroy?.();
    },
  };
};

// The program's input and output, for messages alone. Whatever else would be printed there,
// by the program or by JavaScript it binds, goes where the log does: one stray line, and an
// agent takes the rest for nonsense.
const mcpAlone = async () => {
  const [{ stdin, stdout, stderr }, { Console }] = [await import("node:process"), await import("node:console")];
  const out = stdout.write.bind(stdout);
  const aside = (text) => void stderr.write(text);
  stdout.write = stderr.write.bind(stderr);
  globalThis.console = new Console(stderr, stderr);
  // Whoever read the answers has gone: the end of the input says the same.
  stdout.on("error", () => {});
  return { input: stdin, write: (line) => void out(`${line}\n`), output: { print: (text) => aside(`${text}\n`), write: aside, flush() {} } };
};

// From here on the names are the loader's (`llm.mjs` says how).

// `cairn:mcp`, as the program's `extern` finds it. A call's arguments are a stranger's model's:
// an agent that a tool runs begins with text from outside in its conversation, and asks
// before it changes anything. The mark is off again when the call is answered, since the
// task that serves goes on to the next request.
OWN_MODULES["cairn:mcp"] = {
  __proto__: null,
  needs: "Agent",
  exports: (hooks) => ({
    __proto__: null,
    read: (sent, tools, server) => {
      const made = mcpRead(sent, tools, server);
      const ctx = hooks.context();
      if (made.Status !== 0) return made;
      ctx.talk = { above: ctx.talk, seen: true, brought: true };
      // For the request's record in the log, and for the model, should the tool break.
      define(ctx.root, "tool", { __proto__: null, name: made.Tool, broke: mcpGave(made.Answer, MCP_BROKE, true) });
      return made;
    },
    gave: (asked, text, failed) => {
      const ctx = hooks.context();
      ctx.talk = ctx.talk?.above;
      if (ctx.root.tool) ctx.root.tool.broke = null;
      return mcpGave(asked, text, failed);
    },
  }),
};
// @end mcp
