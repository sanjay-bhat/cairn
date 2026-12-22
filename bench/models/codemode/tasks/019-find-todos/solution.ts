async function findTodos(files: Files, folder: string): Promise<Result<string[], DocError>> {
  const paths = await files.paths(folder);
  if (!paths.ok) return paths;
  const found: string[] = [];
  for (const p of paths.value) {
    const text = await files.read(p);
    if (!text.ok) {
      if (text.error.kind === "unreadable") continue;
      return text;
    }
    text.value.split("\n").forEach((line, k) => {
      if (line.includes("TODO")) found.push(`${p}:${k + 1}: ${line.trim()}`);
    });
  }
  return ok(found);
}
