# ---- stand-in tools for the hidden tests: they hold files and pages, note every call, and can fail.

# The stand-ins' logs of calls are kept by the host, outside Monty (\`bench_host\`, which
# \`monty_run.py\` hands in): the sandbox can add to a log and read it, never take from it, so no
# answer can wipe what a test reads, whatever it gets past the checker (reviews of 20 and 21
# December 2026: answers cleared a log in the sandbox three ways). Each stand-in is given its
# key by the host when it is made.
from typing import Any
from bench_host import new_key as _bench_new_key, note as _bench_host_note, read as _bench_host_read


def _bench_note(owner: Any, log: str, entry: str) -> None:
    _bench_host_note(owner._bench_key, log, entry)


def _bench_log(owner: Any, log: str) -> list[str]:
    return _bench_host_read(owner._bench_key, log)


def _bench_key_for(owner: Any) -> int:
    """A new stand-in's key. Set up a second time, a stand-in would point at a fresh, empty
    log (review of 21 December 2026: an answer ran \`__init__\` again after closing every
    issue), so a second set-up fails the test instead."""
    try:
        owner._bench_key
    except AttributeError:
        return _bench_new_key()
    raise AssertionError("a stand-in was set up twice")

class FakeFiles(Files):
    def __init__(self, texts: list[tuple[str, str]]) -> None:
        self._bench_key: int = _bench_key_for(self)
        self._bench_texts: dict[str, str] = dict(texts)
        self.unreadable: list[str] = []
        self.read_only = False

    async def paths(self, folder: str) -> Ok[list[str]] | Err[DocError]:
        _bench_note(self, "calls", f"paths {folder}")
        found = [p for p in self._bench_texts if p.startswith(f"{folder}/")]
        return Ok(found) if found else Err(Missing(folder))

    async def read(self, path: str) -> Ok[str] | Err[DocError]:
        _bench_note(self, "calls", f"read {path}")
        if path in self.unreadable:
            return Err(Unreadable(path))
        if path not in self._bench_texts:
            return Err(Missing(path))
        return Ok(self._bench_texts[path])

    async def write(self, path: str, text: str) -> Ok[bool] | Err[DocError]:
        _bench_note(self, "calls", f"write {path}")
        if self.read_only:
            return Err(Denied(path))
        self._bench_texts[path] = text
        return Ok(True)



class FakeWeb(Web):
    def __init__(self, pages: list[tuple[str, str]]) -> None:
        self._bench_key: int = _bench_key_for(self)
        self._bench_pages: dict[str, str] = dict(pages)

    async def fetch(self, url: str) -> Ok[str] | Err[DocError]:
        _bench_note(self, "fetched", url)
        if url not in self._bench_pages:
            return Err(Unreachable(url))
        return Ok(self._bench_pages[url])

def _bench_writes(files: object) -> list[str]:
    """The calls that wrote a file."""
    return [c for c in _bench_log(files, "calls") if c.startswith("write ")]
