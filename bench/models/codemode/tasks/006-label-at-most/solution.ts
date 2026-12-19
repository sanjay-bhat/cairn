async function labelAtMost(tracker: Tracker, label: string, max: number): Promise<Result<number, ToolError>> {
  const open = await tracker.search("open");
  if (!open.ok) return open;
  let n = 0;
  for (const i of open.value) {
    if (n >= max) break;
    if (!i.labels.includes(label)) {
      const r = await tracker.label(i.id, label);
      if (!r.ok) return r;
      n++;
    }
  }
  return ok(n);
}
