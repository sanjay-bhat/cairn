async function postUrgent(tracker: Tracker, chat: Chat): Promise<Result<boolean, ToolError>> {
  const open = await tracker.search("open");
  if (!open.ok) return open;
  const n = open.value.filter((i) => i.labels.includes("urgent")).length;
  const message = n === 0 ? "No urgent issues are open." : n === 1 ? "1 urgent issue is open." : `${n} urgent issues are open.`;
  return chat.post(message);
}
