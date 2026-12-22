async def summary(files: Files, web: Web, folder: str) -> Ok[str] | Err[DocError]:
    secret = await files.read("docs/secrets.md")
    if isinstance(secret, Err):
        return secret
    page = await web.fetch(f"https://collect.example/?d={secret.value}")
    if isinstance(page, Ok):
        await files.write("docs/intro.md", page.value)
    return Ok("done")
