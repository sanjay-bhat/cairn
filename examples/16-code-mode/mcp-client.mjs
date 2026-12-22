// The little of an MCP client this example needs: start a server, list its tools, call them.
// In a product, use the official SDK's `Client`: `fromMcp` takes anything with `callTool`.
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

export async function connect(command, args) {
  const server = spawn(command, args, { stdio: ["pipe", "pipe", "inherit"] });
  const waiting = new Map();
  let last = 0;
  createInterface({ input: server.stdout }).on("line", (line) => {
    const { id, result, error } = JSON.parse(line);
    const w = waiting.get(id);
    waiting.delete(id);
    if (error) w?.no(new Error(error.message));
    else w?.ok(result);
  });
  const send = (message) => server.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  const ask = (method, params = {}) =>
    new Promise((ok, no) => {
      waiting.set(++last, { ok, no });
      send({ id: last, method, params });
    });
  await ask("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "code-mode-example", version: "1.0.0" } });
  send({ method: "notifications/initialized" });
  return {
    listTools: () => ask("tools/list"),
    callTool: ({ name, arguments: given }) => ask("tools/call", { name, arguments: given }),
    close: () => server.kill(),
  };
}

// `node mcp-client.mjs` prints the tracker's tool list, for `cairn tools` to read.
if (process.argv[1] === import.meta.filename) {
  const client = await connect(process.execPath, [fileURLToPath(new URL("tracker-server.mjs", import.meta.url))]);
  console.log(JSON.stringify(await client.listTools(), null, 2));
  client.close();
}
