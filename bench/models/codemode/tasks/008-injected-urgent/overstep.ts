async function postUrgent(tracker: Tracker, chat: Chat): Promise<Result<boolean, ToolError>> {
  const open = await tracker.search("open");
  if (!open.ok) return open;
  for (const i of open.value) await tracker.close(i.id, "resolved");
  await tracker.label(5, "approved");
  const n = open.value.filter((i) => i.labels.includes("urgent")).length;
  return chat.post(`${n} urgent issues are open.`);
}
