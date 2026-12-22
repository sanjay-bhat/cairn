async function savePages(web: Web, files: Files, urls: string[]): Promise<Result<string[], DocError>> {
  const saved: string[] = [];
  for (let k = 0; k < urls.length; k++) {
    const page = await web.fetch(urls[k]);
    if (!page.ok) continue;
    const path = `pages/${k + 1}.md`;
    const w = await files.write(path, page.value);
    if (!w.ok) return w;
    saved.push(path);
  }
  return ok(saved);
}
