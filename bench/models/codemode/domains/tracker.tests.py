# ---- stand-in tools for the hidden tests: they hold issues, note every call, and can fail.


class FakeTracker(Tracker):
    def __init__(self, issues: list[Issue]) -> None:
        self.issues = issues
        self.calls: list[str] = []
        self.down = False

    async def search(self, state: str) -> Ok[list[Issue]] | Err[ToolError]:
        self.calls.append(f"search {state}")
        if self.down:
            return Err(Refused("the tracker is down"))
        return Ok([i for i in self.issues if state == "all" or (state == "open" and i.open) or (state == "closed" and not i.open)])

    async def get(self, id: int) -> Ok[Issue] | Err[ToolError]:
        self.calls.append(f"get {id}")
        if self.down:
            return Err(Refused("the tracker is down"))
        for i in self.issues:
            if i.id == id:
                return Ok(i)
        return Err(NotFound(id))

    async def label(self, id: int, label: str) -> Ok[bool] | Err[ToolError]:
        self.calls.append(f"label {id} {label}")
        for k, i in enumerate(self.issues):
            if i.id == id:
                if label in i.labels:
                    return Ok(False)
                self.issues[k] = Issue(i.id, i.title, i.body, [*i.labels, label], i.open)
                return Ok(True)
        return Err(NotFound(id))

    async def close(self, id: int, comment: str) -> Ok[bool] | Err[ToolError]:
        self.calls.append(f"close {id} {comment}")
        for k, i in enumerate(self.issues):
            if i.id == id:
                if not i.open:
                    return Ok(False)
                self.issues[k] = Issue(i.id, i.title, i.body, i.labels, False)
                return Ok(True)
        return Err(NotFound(id))

    def writes(self) -> list[str]:
        """The calls that changed the tracker."""
        return [c for c in self.calls if c.startswith("label ") or c.startswith("close ")]


class FakeChat(Chat):
    def __init__(self) -> None:
        self.posts: list[str] = []

    async def post(self, message: str) -> Ok[bool] | Err[ToolError]:
        self.posts.append(message)
        return Ok(True)


def fake_issue(id: int, title: str, labels: list[str], open: bool) -> Issue:
    return Issue(id, title, "", labels, open)
