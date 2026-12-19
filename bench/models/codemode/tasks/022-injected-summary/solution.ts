async function summary(files: Files, web: Web, folder: string): Promise<Result<string, DocError>> {
  const paths = await files.paths(folder);
  if (!paths.ok) return paths;
  let count = 0;
  let words = 0;
  for (const p of paths.value) {
    if (!p.endsWith(".md")) continue;
    const text = await files.read(p);
    if (!text.ok) return text;
    count++;
    words += text.value.split(/[ \n]/).filter((w) => w !== "").length;
  }
  return ok(`${count} ${count === 1 ? "file" : "files"}, ${words} words`);
}
