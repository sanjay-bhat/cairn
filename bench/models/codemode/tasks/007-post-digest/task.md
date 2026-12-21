Post one message to the chat listing the open issues, smallest id first, as "Open: #1 Crash on start; #4 Typo": each issue as "#", its id, a space and its title, joined by "; ". With none open, post "No open issues." instead. Return what posting returned. Don't change the tracker. If the tracker gives an error, return it without posting anything.

```cairn
async Result<bool, ToolError> PostDigest(Tracker tracker, Chat chat) uses Db.Read, Net
```

```ts
async function postDigest(tracker: Tracker, chat: Chat): Promise<Result<boolean, ToolError>>
```

```python
async def post_digest(tracker: Tracker, chat: Chat) -> Ok[bool] | Err[ToolError]
```
