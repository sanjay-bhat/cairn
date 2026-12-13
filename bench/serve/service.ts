// Benchmark: the same service as `service.crn`, as plain TypeScript on Node's own
// `node:http`, with no framework. It is here to show what the engine and its HTTP server
// cost by themselves: what Cairn takes beyond this is Cairn's, and what this takes beyond
// Rust is the host's.
import { createServer } from "node:http";

type Turn = { role: string; text: string };
type Ask = { user: string; question: string; history: Turn[] };
type Reply = { answer: string; cites: number[]; tokens: number };

const utf8 = new TextEncoder();

/** Whether `value` is an object with exactly these properties. */
function only(value: unknown, names: string[]): value is Record<string, unknown> {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return false;
  const keys = Object.keys(value);
  return keys.length === names.length && names.every((name) => Object.hasOwn(value, name));
}

/** The body as an `Ask`, read exactly, or null. */
function readAsk(text: string): Ask | null {
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    return null;
  }
  if (!only(value, ["user", "question", "history"])) return null;
  if (typeof value.user !== "string" || typeof value.question !== "string" || !Array.isArray(value.history)) return null;
  for (const turn of value.history) {
    if (!only(turn, ["role", "text"]) || typeof turn.role !== "string" || typeof turn.text !== "string") return null;
  }
  return value as Ask;
}

/** The model's reply as a `Reply`, or null. */
function readReply(text: string): Reply | null {
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    return null;
  }
  if (!only(value, ["answer", "cites", "tokens"])) return null;
  if (typeof value.answer !== "string" || !Number.isInteger(value.tokens) || !Array.isArray(value.cites)) return null;
  if (!value.cites.every((cite) => Number.isInteger(cite))) return null;
  return value as Reply;
}

/** The prompt a model would get: an instruction, the conversation, then the question. */
function prompt(ask: Ask): string {
  const lines = ["You answer questions about orders. Be brief."];
  for (const turn of ask.history) lines.push(`${turn.role}: ${turn.text.trim()}`);
  lines.push(`user (${ask.user}): ${ask.question.trim()}`);
  return lines.join("\n");
}

/** The stand-in for a model: the reply's text, as a model would send it. */
async function model(text: string): Promise<string> {
  const raw = utf8.encode(text);
  let sum = 7;
  for (let i = 0; i < raw.length; i++) sum = (sum * 31 + raw[i]) % 1000003;
  const words = text.split(" ").length;
  return `{"answer":"Order ${(sum % 9000) + 1000} has shipped (${words} words read).","cites":[${sum % 7},${sum % 11},${sum % 13}],"tokens":${Math.floor(raw.length / 4)}}`;
}

async function handle(method: string, path: string, type: string, body: string): Promise<[number, string, string]> {
  if (method === "POST" && path === "/ask") {
    const ask = type.split(";")[0].trim().toLowerCase() === "application/json" ? readAsk(body) : null;
    if (ask === null) return [400, "application/json", JSON.stringify({ error: "invalid" })];
    const text = prompt(ask);
    const reply = readReply(await model(text));
    if (reply === null) return [502, "", ""];
    const answer = { user: ask.user, answer: reply.answer, cites: reply.cites, tokens: reply.tokens, promptBytes: utf8.encode(text).length };
    return [200, "application/json", JSON.stringify(answer)];
  }
  if (path === "/health") return [200, "text/plain; charset=utf-8", "ok"];
  return [404, "", ""];
}

const strict = new TextDecoder("utf-8", { fatal: true });
const server = createServer((req, res) => {
  const chunks: Buffer[] = [];
  req.on("data", (chunk) => chunks.push(chunk));
  req.on("end", async () => {
    let body: string;
    try {
      body = strict.decode(Buffer.concat(chunks));
    } catch {
      res.writeHead(400).end();
      return;
    }
    const path = (req.url ?? "/").split("?")[0];
    const [status, type, text] = await handle(req.method ?? "GET", path, req.headers["content-type"] ?? "", body);
    res.writeHead(status, type === "" ? { "cache-control": "no-store" } : { "content-type": type, "cache-control": "no-store" });
    res.end(text);
  });
});

const port = Number(process.env.PORT ?? 8080);
server.listen(port, "127.0.0.1", () => console.error(`listening on ${server.address().port}`));
for (const signal of ["SIGINT", "SIGTERM"]) process.once(signal, () => process.exit(0));
