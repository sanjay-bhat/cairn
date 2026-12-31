// A registry on this machine that answers as npm's does, for tests of `cairn add` and its like
// (decision 0147), and `cairn publish` (0148). It holds what it is given and nothing else.

import { createHash } from "node:crypto";
import { createServer } from "node:http";
import { gzipSync } from "node:zlib";

const DAY = 86_400_000;

// A tar archive of `entries`: `[path, text]`, or an object with what a head can say.
export function tar(entries) {
  const parts = [];
  for (const entry of entries) {
    const { path, body = "", kind = "0", link = "", prefix = "", size } = Array.isArray(entry) ? { path: entry[0], body: entry[1] } : entry;
    const bytes = Buffer.from(body);
    const head = Buffer.alloc(512);
    const put = (text, at) => head.write(text, at, "utf8");
    put(path.slice(0, 100), 0);
    put("0000644\0", 100);
    put("0000000\0", 108);
    put("0000000\0", 116);
    put(`${(size ?? bytes.length).toString(8).padStart(11, "0")}\0`, 124);
    put("00000000000\0", 136);
    put("        ", 148);
    put(kind, 156);
    put(link, 157);
    put("ustar\0" + "00", 257);
    put(prefix, 345);
    const sum = head.reduce((a, b) => a + b, 0);
    put(`${sum.toString(8).padStart(6, "0")}\0 `, 148);
    parts.push(head, bytes, Buffer.alloc((512 - (bytes.length % 512)) % 512));
  }
  parts.push(Buffer.alloc(1024));
  return Buffer.concat(parts);
}

export const pack = (files) => gzipSync(tar(Object.entries(files).map(([path, body]) => [`package/${path}`, body])));

export const hash = (archive) => `sha512-${createHash("sha512").update(archive).digest("base64")}`;

// Starts one. `all` may change while it runs: each is `{name, version, days, files, engines,
// deprecated, archive, integrity, tarball}`, of which the last five are made where they are left
// out. `asked` lists every request, as `GET /slugs`.
export async function registry(all) {
  const asked = [];
  let origin = "";
  const archive = (p) => p.archive ?? pack({ "package.json": JSON.stringify({ name: p.name, version: p.version }), ...p.files });
  const server = createServer((request, response) => {
    const path = decodeURIComponent(request.url);
    // An advisory about each package that has a `flaw`, and about no other.
    if (path === "/-/npm/v1/security/advisories/bulk") {
      const known = Object.fromEntries(all.filter((p) => p.flaw).map((p) => [p.name, [{ severity: "high", title: p.flaw }]]));
      return request.resume().on("end", () => response.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify(known)));
    }
    asked.push(`${request.method} ${path}`);
    // What `npm publish` sends: the archive is an attachment, in base64.
    if (request.method === "PUT") {
      const parts = [];
      return request.on("data", (d) => parts.push(d)).on("end", () => {
        const said = JSON.parse(Buffer.concat(parts));
        const [version, meta] = Object.entries(said.versions)[0];
        const archive = Buffer.from(Object.values(said._attachments)[0].data, "base64");
        if (all.some((p) => p.name === said.name && p.version === version)) return response.writeHead(403, { "content-type": "application/json" }).end('{"error":"it is there already"}');
        all.push({ name: said.name, version, days: 0, engines: meta.engines ?? null, archive, meta, access: said.access, token: request.headers.authorization });
        response.writeHead(201, { "content-type": "application/json" }).end('{"ok":true}');
      });
    }
    const answer = (status, body, type) => response.writeHead(status, { "content-type": type }).end(body);
    const packed = path.match(/^\/((?:@[^/]+\/)?[^/]+)\/-\/[^/]+-(\d+\.\d+\.\d+)\.tgz$/);
    if (packed) {
      const p = all.find((p) => p.name === packed[1] && p.version === packed[2]);
      return p ? answer(200, archive(p), "application/octet-stream") : answer(404, "{}", "application/json");
    }
    const of = all.filter((p) => `/${p.name}` === path);
    if (of.length === 0) return answer(404, '{"error":"Not found"}', "application/json");
    const versions = {};
    const time = {};
    for (const p of of) {
      time[p.version] = new Date(Date.now() - ((p.days ?? 30) + 0.1) * DAY).toISOString();
      versions[p.version] = {
        name: p.name,
        version: p.version,
        engines: p.engines === undefined ? { cairn: ">=0.2" } : p.engines,
        ...(p.deprecated ? { deprecated: p.deprecated } : {}),
        _npmUser: { name: p.by ?? "ana", email: "ana@example.com" },
        dist: { ...(p.proved ? { attestations: { provenance: { predicateType: "https://slsa.dev/provenance/v1" } } } : {}), integrity: p.integrity ?? hash(archive(p)), tarball: p.tarball ?? `${origin}/${p.name}/-/${p.name.split("/").pop()}-${p.version}.tgz` },
      };
    }
    answer(200, JSON.stringify({ name: of[0].name, versions, time }), "application/json");
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  origin = `http://127.0.0.1:${server.address().port}`;
  return { origin, asked, all, close: () => server.close() };
}
