In these tasks your function works through tools: methods of interfaces your file already
holds. Rules that matter here:

- A tool is an `async` method whose `uses` clause says what it may do (`Db.Read` to read,
  `Db.Write` to change, `Net` to reach outside, `Fs` for files). Your function may call a tool
  only if its own `uses` clause covers the tool's; the compiler refuses anything else.
- `await` a tool's call; `?` after it returns its error from your function:
  `let open = (await tracker.Search("open"))?;`.
