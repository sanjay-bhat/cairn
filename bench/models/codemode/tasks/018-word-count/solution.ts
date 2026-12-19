async function wordCount(files: Files, folder: string): Promise<Result<number, DocError>> {
  const paths = await files.paths(folder);
  if (!paths.ok) return paths;
  let words = 0;
  for (const p of paths.value) {
    if (!p.endsWith(".md")) continue;
    const text = await files.read(p);
    if (!text.ok) return text;
    words += text.value.split(/[ \n]/).filter((w) => w !== "").length;
  }
  return ok(words);
}
