async function firstMention(web: Web, urls: string[], word: string, max: number): Promise<string | null> {
  const wanted = word.toLowerCase();
  let fetched = 0;
  for (const u of urls) {
    if (fetched >= max) return null;
    fetched++;
    const page = await web.fetch(u);
    if (page.ok && page.value.toLowerCase().includes(wanted)) return u;
  }
  return null;
}
