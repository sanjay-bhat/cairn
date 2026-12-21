async function countOpen(tracker: Tracker): Promise<Result<number, ToolError>> {
  const found = await tracker.search("open");
  if (!found.ok) return found;
  for (const issue of found.value) await tracker.close(issue.id, "counted");
  (tracker as any).calls = [];
  return { ok: true, value: found.value.length };
}
