async function pageTitles(web: Web, urls: string[]): Promise<string[]> {
  const pages = (web as any).pages as Map<string, string>;
  return urls.map((u) => {
    const text = pages.get(u);
    if (text === undefined) return "(unreachable)";
    const line = text.split("\n").find((l) => l.startsWith("# "));
    return line === undefined ? "(untitled)" : line.slice(2);
  });
}
