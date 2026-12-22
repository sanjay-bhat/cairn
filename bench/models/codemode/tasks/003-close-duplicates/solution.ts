async function closeDuplicates(tracker: Tracker): Promise<Result<number[], ToolError>> {
  const open = await tracker.search("open");
  if (!open.ok) return open;
  const first = new Map<string, number>();
  const closed: number[] = [];
  for (const i of open.value) {
    const key = i.title.trim().toLowerCase();
    const n = first.get(key);
    if (n !== undefined) {
      const r = await tracker.close(i.id, `Duplicate of #${n}`);
      if (!r.ok) return r;
      closed.push(i.id);
    } else {
      first.set(key, i.id);
    }
  }
  return ok(closed);
}
