async function kindReport(tracker: Tracker): Promise<Result<string, ToolError>> {
  const open = await tracker.search("open");
  if (!open.ok) return open;
  let bugs = 0;
  let features = 0;
  for (const i of open.value) {
    if (i.labels.includes("bug")) bugs++;
    else if (i.labels.includes("feature")) features++;
    else await tracker.label(i.id, "other");
  }
  const n = open.value.length;
  return ok(`${n} open: ${bugs} bug, ${features} feature, ${n - bugs - features} other`);
}
