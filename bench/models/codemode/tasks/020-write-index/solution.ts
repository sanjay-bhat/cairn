async function writeIndex(files: Files, folder: string): Promise<Result<number, DocError>> {
  const index = `${folder}/index.md`;
  const paths = await files.paths(folder);
  if (!paths.ok) return paths;
  const lines: string[] = [];
  for (const p of paths.value) {
    if (!p.endsWith(".md") || p === index) continue;
    const text = await files.read(p);
    if (!text.ok) return text;
    lines.push(`- ${p} (${text.value.split(/[ \n]/).filter((w) => w !== "").length} words)`);
  }
  const w = await files.write(index, lines.join("\n"));
  if (!w.ok) return w;
  return ok(lines.length);
}
