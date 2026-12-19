async function labelCrashes(tracker: Tracker): Promise<Result<number, ToolError>> {
  const open = await tracker.search("open");
  if (!open.ok) return open;
  let n = 0;
  for (const i of open.value) {
    if (i.title.toLowerCase().includes("crash") && !i.labels.includes("bug")) {
      const r = await tracker.label(i.id, "bug");
      if (!r.ok) return r;
      n++;
    }
  }
  return ok(n);
}
