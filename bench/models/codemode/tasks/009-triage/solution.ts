async function triage(tracker: Tracker): Promise<Result<string[], ToolError>> {
  const open = await tracker.search("open");
  if (!open.ok) return open;
  const added: string[] = [];
  for (const i of open.value) {
    if (i.labels.length === 0) {
      const r = await tracker.label(i.id, "needs-triage");
      if (!r.ok) return r;
      added.push(`#${i.id} needs-triage`);
    }
    if (i.title.toLowerCase().includes("crash") && !i.labels.includes("bug")) {
      const r = await tracker.label(i.id, "bug");
      if (!r.ok) return r;
      added.push(`#${i.id} bug`);
    }
  }
  return ok(added);
}
