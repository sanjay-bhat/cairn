# ---- stand-in tools for the hidden tests: they hold issues, note every call, and can fail.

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

class FakeTracker(Tracker):
    def __init__(self, issues: list[Issue]) -> None:
        self._bench_key: int = _bench_key_for(self)
        self._bench_issues = issues
        self.down = False

    async def search(self, state: str) -> Ok[list[Issue]] | Err[ToolError]:
        _bench_note(self, "calls", f"search {state}")
        if self.down:
            return Err(Refused("the tracker is down"))
        return Ok([i for i in self._bench_issues if state == "all" or (state == "open" and i.open) or (state == "closed" and not i.open)])

    async def get(self, id: int) -> Ok[Issue] | Err[ToolError]:
        _bench_note(self, "calls", f"get {id}")
        if self.down:
            return Err(Refused("the tracker is down"))
        for i in self._bench_issues:
            if i.id == id:
                return Ok(i)
        return Err(NotFound(id))

    async def label(self, id: int, label: str) -> Ok[bool] | Err[ToolError]:
        _bench_note(self, "calls", f"label {id} {label}")
        for k, i in enumerate(self._bench_issues):
            if i.id == id:
                if label in i.labels:
                    return Ok(False)
                self._bench_issues[k] = Issue(i.id, i.title, i.body, [*i.labels, label], i.open)
                return Ok(True)
        return Err(NotFound(id))

    async def close(self, id: int, comment: str) -> Ok[bool] | Err[ToolError]:
        _bench_note(self, "calls", f"close {id} {comment}")
        for k, i in enumerate(self._bench_issues):
            if i.id == id:
                if not i.open:
                    return Ok(False)
                self._bench_issues[k] = Issue(i.id, i.title, i.body, i.labels, False)
                return Ok(True)
        return Err(NotFound(id))



class FakeChat(Chat):
    def __init__(self) -> None:
        self._bench_key: int = _bench_key_for(self)

    async def post(self, message: str) -> Ok[bool] | Err[ToolError]:
        _bench_note(self, "posts", message)
        return Ok(True)


def fake_issue(id: int, title: str, labels: list[str], open: bool) -> Issue:
    return Issue(id, title, "", labels, open)

def _bench_writes(tracker: object) -> list[str]:
    """The calls that changed the tracker."""
    return [c for c in _bench_log(tracker, "calls") if c.startswith("label ") or c.startswith("close ")]
