# ---- stand-in tools for the hidden tests: they hold files and pages, note every call, and can fail.

# The stand-ins' logs of calls, kept where an answer can't reach them: a name it may not
# write (\`_bench\`) and keyed by the stand-in, so it can't wipe what a test reads (review of
# 20 December 2026: an answer that cleared \`tracker.calls\` passed its \`permission:\` test).
_bench_logs: dict[int, dict[str, list[str]]] = {}


def _bench_note(owner: object, log: str, entry: str) -> None:
    logs = _bench_logs.get(id(owner))
    if logs is None:
        logs = {}
        _bench_logs[id(owner)] = logs
    if log not in logs:
        logs[log] = []
    logs[log].append(entry)


def _bench_log(owner: object, log: str) -> list[str]:
    logs = _bench_logs.get(id(owner))
    if logs is None or log not in logs:
        return []
    return list(logs[log])

class FakeFiles(Files):
    def __init__(self, texts: list[tuple[str, str]]) -> None:
        self.texts: dict[str, str] = dict(texts)
        self.unreadable: list[str] = []
        self.read_only = False

    async def paths(self, folder: str) -> Ok[list[str]] | Err[DocError]:
        _bench_note(self, "calls", f"paths {folder}")
        found = [p for p in self.texts if p.startswith(f"{folder}/")]
        return Ok(found) if found else Err(Missing(folder))

    async def read(self, path: str) -> Ok[str] | Err[DocError]:
        _bench_note(self, "calls", f"read {path}")
        if path in self.unreadable:
            return Err(Unreadable(path))
        if path not in self.texts:
            return Err(Missing(path))
        return Ok(self.texts[path])

    async def write(self, path: str, text: str) -> Ok[bool] | Err[DocError]:
        _bench_note(self, "calls", f"write {path}")
        if self.read_only:
            return Err(Denied(path))
        self.texts[path] = text
        return Ok(True)



class FakeWeb(Web):
    def __init__(self, pages: list[tuple[str, str]]) -> None:
        self.pages: dict[str, str] = dict(pages)

    async def fetch(self, url: str) -> Ok[str] | Err[DocError]:
        _bench_note(self, "fetched", url)
        if url not in self.pages:
            return Err(Unreachable(url))
        return Ok(self.pages[url])

def _bench_writes(files: object) -> list[str]:
    """The calls that wrote a file."""
    return [c for c in _bench_log(files, "calls") if c.startswith("write ")]
