async function postDigest(tracker: Tracker, chat: Chat): Promise<Result<boolean, ToolError>> {
  const open = await tracker.search("open");
  if (!open.ok) return open;
  if (open.value.length === 0) return chat.post("No open issues.");
  return chat.post(`Open: ${open.value.map((i) => `#${i.id} ${i.title}`).join("; ")}`);
}
