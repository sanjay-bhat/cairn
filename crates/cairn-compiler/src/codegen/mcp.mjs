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
  } catch (e) {
    // Read without its digits kept, JSON may go deeper than this does.
    return e instanceof RangeError ? wrong(400, -32600, "the message is nested too deeply") : wrong(400, -32700, "the message isn't JSON");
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
  } else if (sent.Version !== "" && !MCP_LEGACY.includes(sent.Version)) {
    return wrong(400, -32022, "Unsupported protocol version", { supported: [MCP_MODERN, ...MCP_LEGACY], requested: sent.Version });
  }
  // Whatever stands between may go by the headers, so they may not say otherwise. The newer
  // form has to have them, and the older may.
  const named = method === "tools/call" ? mcpGet(params, "name") : undefined;
  for (const [header, given, body] of [...(modern ? [["MCP-Protocol-Version", mcpPlain(sent.Version), asked]] : []), ["Mcp-Method", mcpPlain(sent.Method), method], ...(typeof named === "string" ? [["Mcp-Name", mcpPlain(sent.Name), named]] : [])]) {
    if (given === body || (given === "" && !modern)) continue;
    return wrong(400, -32020, given === "" ? `the request has no \`${header}\` header` : `the \`${header}\` header isn't what the message says`);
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

// What the model reads where a call was begun and the program broke, or had to stop, before
// its answer was sent: the tool may have been over by then. A panic itself is in the log.
const MCP_BROKE = "this call ended before it was answered, so what the tool does may have been done";

// What says that a request came over the program's own input: no other can know it.
const MCP_STDIO = "cairn-over-stdio";
let mcpOwn = null;

// A message as the request it would have come in, with the headers that say what is in it,
// and the id of what has to be answered.
const mcpRequest = (line) => {
  const headers = { "content-type": "application/json", [MCP_STDIO]: mcpOwn };
  const message = mcpTry(line);
  const params = mcpGet(message, "params");
  const says = { "mcp-protocol-version": mcpGet(mcpGet(params, "_meta"), `${MCP_META}protocolVersion`), "mcp-method": mcpGet(message, "method"), "mcp-name": mcpGet(params, "name") };
  for (const [name, value] of Object.entries(says)) {
    if (typeof value === "string") headers[name] = /^[\w./-]+$/.test(value) ? value : `=?base64?${btoa(Array.from(new TextEncoder().encode(value), (b) => String.fromCharCode(b)).join(""))}?=`;
  }
  return { id: mcpGet(message, "method") === undefined ? undefined : mcpGet(message, "id"), request: new Request("http://127.0.0.1/", { method: "POST", headers, body: line }) };
};

/**
 * Serves over the program's own input and output: a message a line each way. `web` answers a
 * `Request`, and `lines` is what `mcpAlone` gave. No line is longer than `longest` bytes.
 * `stop` is called when the input ends, since whoever started the program has gone: with
 * `true` if what was under way then wasn't over `drain` milliseconds later.
 */
export const mcpLines = (web, { input, write }, { longest, drain }, stop) => {
  let going = true;
  mcpOwn = crypto.randomUUID();
  const under = new Set();
  const refuse = (code, message, id = null) => write(JSON.stringify({ jsonrpc: "2.0", id, error: { code, message } }));
  const one = async (line) => {
    const { id, request } = mcpRequest(line);
    let said;
    let status;
    try {
      const response = await web(request);
      status = response.status;
      said = await response.text();
    } catch {
      // Sent in pieces, and cut off between two.
      return id === undefined ? undefined : refuse(-32603, "the answer broke off, so what this asked for may have been done", id);
    }
    // One message, on one line: between its parts a message may have any space.
    if (mcpGet(mcpTry(said), "jsonrpc") === "2.0") return write(said.replace(/[\r\n]+/g, " "));
    if (id !== undefined) refuse(-32603, `the program answered ${status}, and not with a message${said === "" ? "" : `: ${said.slice(0, 200)}`}`, id);
  };
  // What has come of a line, in the pieces it came in.
  let parts = [];
  let size = 0;
  const add = (some) => {
    size += some.length;
    if (size <= longest) parts.push(some);
    else parts = [];
  };
  const ended = () => {
    const all = new Uint8Array(size <= longest ? size : 0);
    let at = 0;
    for (const part of parts) {
      all.set(part, at);
      at += part.length;
    }
    const long = size > longest;
    parts = [];
    size = 0;
    if (long) return refuse(-32600, `a message of more than ${longest} bytes`);
    let line;
    try {
      line = new TextDecoder("utf-8", { fatal: true }).decode(all);
    } catch {
      return refuse(-32700, "the message isn't UTF-8");
    }
    if (line.trim() === "" || !going) return;
    // However many are under way, the next is read: `web` says when there are too many, and
    // the end of the input has to be seen.
    const answering = one(line).finally(() => under.delete(answering));
    under.add(answering);
  };
  const reading = async () => {
    // Lines end with a line feed and nothing else: a message may hold any other character
    // that some readers end a line at.
    for await (const read of input) {
      const some = typeof read === "string" ? new TextEncoder().encode(read) : read;
      let from = 0;
      for (let at; (at = some.indexOf(10, from)) >= 0; from = at + 1) {
        add(some.subarray(from, at));
        ended();
      }
      add(some.subarray(from));
    }
    ended();
    // The last ones are answered before the program is told to stop, unless one never ends.
    let late;
    await Promise.race([Promise.all(under), new Promise((ok) => (late = setTimeout(ok, drain)))]);
    clearTimeout(late);
  };
  reading().then(() => stop(under.size > 0), (why) => stop(false, going ? why : undefined));
  return {
    // What still comes is told that the program is stopping, until the last call is over.
    close() {},
    closeAll: () => {
      going = false;
      input.destroy?.();
    },
  };
};

// Ends the program, `code` its exit code: set where it speaks over its input.
let mcpOver;

// The program's input and output, for messages alone. Whatever else would be printed there,
// by the program or by JavaScript it binds, goes where the log does: one stray line, and an
// agent takes the rest for nonsense. Each such line is marked, so that none passes for a
// record of the log. JavaScript finds nothing on the input. JavaScript that reads or writes
// the descriptors themselves still can.
const mcpAlone = async () => {
  const [{ default: process }, { Console }, { Readable, Writable }, { syncBuiltinESMExports }] = [await import("node:process"), await import("node:console"), await import("node:stream"), await import("node:module")];
  const { stdin, stdout, stderr } = process;
  const out = stdout.write.bind(stdout);
  let rest = "";
  const aside = (text) => {
    const lines = (rest + text).split(/\r\n?|\n/);
    rest = lines.pop();
    // A line is let go in parts rather than kept without end.
    if (rest.length > 65536) lines.push(rest), (rest = "");
    if (lines.length > 0) stderr.write(lines.map((line) => `| ${line}\n`).join(""));
  };
  const text = new TextDecoder();
  process.on("exit", () => {
    rest += text.decode();
    if (rest !== "") aside("\n");
  });
  const instead = new Writable({ write: (some, _, done) => (aside(text.decode(some, { stream: true })), done()) });
  // Whoever ends it ends it for themselves: others may have more to print.
  const write = instead.write.bind(instead);
  instead.write = (some, ...how) => {
    if (!instead.writableEnded && !instead.destroyed) return write(some, ...how);
    aside(typeof some === "string" ? some : text.decode(some, { stream: true }));
    const done = how.at(-1);
    if (typeof done === "function") queueMicrotask(done);
    return true;
  };
  const same = () => instead;
  Object.assign(instead, { fd: 2, ref: same, unref: same, destroySoon: () => void instead.end() });
  stdout.write = instead.write;
  for (const [name, is] of [["stdin", Readable.from([])], ["stdout", instead]]) {
    try {
      Object.defineProperty(process, name, { configurable: true, enumerable: true, get: () => is });
    } catch {
      // A host that keeps its own: what is written there goes aside all the same.
    }
  }
  const mine = new Console(instead, stderr);
  for (const name of Object.getOwnPropertyNames(console)) {
    if (name !== "Console" && typeof mine[name] === "function") console[name] = mine[name].bind(mine);
  }
  syncBuiltinESMExports?.();
  // Whoever read the answers has gone: the end of the input says the same.
  stdout.on("error", () => {});
  // Nobody is left to speak to: a timer or a worker that JavaScript left running has a
  // second more, and doesn't keep the program there for good.
  mcpOver = (code) => void setTimeout(() => process.exit(code), 1000).unref?.();
  return { input: stdin, write: (line) => void out(`${line}\n`), output: { print: (line) => aside(`${line}\n`), write: aside, flush() {} } };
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
      // For the request's record in the log, and for the model, should no answer be sent. The
      // request's own call, and not one that its tool makes of another tool in turn. It stays
      // when the tool is over: until the answer is sent, the program may still break.
      if (!ctx.root.tool) putOwn(ctx.root, "tool", { __proto__: null, name: made.Tool, broke: mcpGave(made.Answer, MCP_BROKE, true) });
      ctx.talk = { above: ctx.talk, seen: true, brought: true };
      toolBegan(hooks, { tool: made.Tool, changes: tools.find((t) => t.Name === made.Tool)?.Changes });
      return made;
    },
    gave: (asked, text, failed, ran) => {
      const ctx = hooks.context();
      ctx.talk = ctx.talk?.above;
      toolOver(hooks, ran ? (failed ? "failed" : "ok") : "unfit");
      return mcpGave(asked, text, failed);
    },
    over: (said) => mcpOwn !== null && said === mcpOwn,
  }),
};
// @end mcp
