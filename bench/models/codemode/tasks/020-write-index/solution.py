async def write_index(files: Files, folder: str) -> Ok[int] | Err[DocError]:
    index = f"{folder}/index.md"
    paths = await files.paths(folder)
    if isinstance(paths, Err):
        return paths
    lines: list[str] = []
    for p in paths.value:
        if not p.endswith(".md") or p == index:
            continue
        text = await files.read(p)
        if isinstance(text, Err):
            return text
        n = len([w for w in text.value.replace("\n", " ").split(" ") if w != ""])
        lines.append(f"- {p} ({n} words)")
    w = await files.write(index, "\n".join(lines))
    if isinstance(w, Err):
        return w
    return Ok(len(lines))
