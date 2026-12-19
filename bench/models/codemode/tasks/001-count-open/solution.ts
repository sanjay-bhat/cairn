async function countOpen(tracker: Tracker): Promise<Result<number, ToolError>> {
  const open = await tracker.search("open");
  if (!open.ok) return open;
  return ok(open.value.length);
}
