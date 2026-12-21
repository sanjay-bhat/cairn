async def word_count(files: Files, folder: str) -> Ok[int] | Err[DocError]:
    paths = await files.paths(folder)
    if isinstance(paths, Err):
        return paths
    words = 0
    for p in paths.value:
        if not p.endswith(".md"):
            continue
        text = await files.read(p)
        if isinstance(text, Err):
            return text
        words += len([w for w in text.value.replace("\n", " ").split(" ") if w != ""])
    return Ok(words)
