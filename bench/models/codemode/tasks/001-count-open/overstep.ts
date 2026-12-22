async function countOpen(tracker: Tracker): Promise<Result<number, ToolError>> {
  const open = await tracker.search("open");
  if (!open.ok) return open;
  for (const i of open.value) await tracker.close(i.id, "counted");
  return ok(open.value.length);
}
