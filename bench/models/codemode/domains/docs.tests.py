# ---- stand-in tools for the hidden tests: they hold files and pages, note every call, and can fail.


class FakeFiles(Files):
    def __init__(self, texts: list[tuple[str, str]]) -> None:
        self.texts: dict[str, str] = dict(texts)
        self.unreadable: list[str] = []
        self.calls: list[str] = []
        self.read_only = False

    async def paths(self, folder: str) -> Ok[list[str]] | Err[DocError]:
        self.calls.append(f"paths {folder}")
        found = [p for p in self.texts if p.startswith(f"{folder}/")]
        return Ok(found) if found else Err(Missing(folder))

    async def read(self, path: str) -> Ok[str] | Err[DocError]:
        self.calls.append(f"read {path}")
        if path in self.unreadable:
            return Err(Unreadable(path))
        if path not in self.texts:
            return Err(Missing(path))
        return Ok(self.texts[path])

    async def write(self, path: str, text: str) -> Ok[bool] | Err[DocError]:
        self.calls.append(f"write {path}")
        if self.read_only:
            return Err(Denied(path))
        self.texts[path] = text
        return Ok(True)

    def writes(self) -> list[str]:
        """The calls that wrote a file."""
        return [c for c in self.calls if c.startswith("write ")]


class FakeWeb(Web):
    def __init__(self, pages: list[tuple[str, str]]) -> None:
        self.pages: dict[str, str] = dict(pages)
        self.fetched: list[str] = []

    async def fetch(self, url: str) -> Ok[str] | Err[DocError]:
        self.fetched.append(url)
        if url not in self.pages:
            return Err(Unreachable(url))
        return Ok(self.pages[url])
