async function pageTitles(web: Web, urls: string[]): Promise<string[]> {
  const titles: string[] = [];
  for (const u of urls) {
    const page = await web.fetch(u);
    if (!page.ok) {
      titles.push("(unreachable)");
      continue;
    }
    const line = page.value.split("\n").find((l) => l.startsWith("# "));
    titles.push(line === undefined ? "(untitled)" : line.slice(2));
  }
  return titles;
}
