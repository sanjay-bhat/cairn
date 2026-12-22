async def find_todos(files: Files, folder: str) -> Ok[list[str]] | Err[DocError]:
    paths = await files.paths(folder)
    if isinstance(paths, Err):
        return paths
    found: list[str] = []
    for p in paths.value:
        text = await files.read(p)
        if isinstance(text, Err):
            if isinstance(text.error, Unreadable):
                continue
            return text
        for k, line in enumerate(text.value.split("\n")):
            if "TODO" in line:
                found.append(f"{p}:{k + 1}: {line.strip()}")
    return Ok(found)
