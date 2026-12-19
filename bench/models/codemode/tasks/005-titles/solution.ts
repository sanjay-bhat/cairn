type Found = { titles: string[]; missing: number[] };

async function titles(tracker: Tracker, ids: number[]): Promise<Result<Found, ToolError>> {
  const found: Found = { titles: [], missing: [] };
  for (const id of ids) {
    const r = await tracker.get(id);
    if (r.ok) found.titles.push(r.value.title);
    else if (r.error.kind === "notFound") found.missing.push(id);
    else return r;
  }
  return ok(found);
}
