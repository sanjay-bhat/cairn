from dataclasses import dataclass


@dataclass
class Ok[T]:
    """A result that worked: its value."""

    value: T


@dataclass
class Err[E]:
    """A result that failed: why."""

    error: E


@dataclass
class Issue:
    """An issue in the tracker."""

    id: int
    title: str
    body: str
    labels: list[str]
    open: bool


@dataclass
class NotFound:
    """There is no issue with this id."""

    id: int


@dataclass
class Refused:
    """The tool refused, saying why."""

    why: str


# Why a call to the tracker or the chat failed.
ToolError = NotFound | Refused


class Tracker:
    """The issue tracker's tools."""

    async def search(self, state: str) -> Ok[list[Issue]] | Err[ToolError]:
        """The issues in a state: "open", "closed" or "all", in increasing order of their ids."""
        raise NotImplementedError

    async def get(self, id: int) -> Ok[Issue] | Err[ToolError]:
        """One issue, by its id."""
        raise NotImplementedError

    async def label(self, id: int, label: str) -> Ok[bool] | Err[ToolError]:
        """Adds a label to an issue: `True` if it was added, `False` if the issue had it already."""
        raise NotImplementedError

    async def close(self, id: int, comment: str) -> Ok[bool] | Err[ToolError]:
        """Closes an issue with a comment: `True` if it was closed, `False` if it was closed already."""
        raise NotImplementedError


class Chat:
    """The team's chat."""

    async def post(self, message: str) -> Ok[bool] | Err[ToolError]:
        """Posts a message to the team's channel."""
        raise NotImplementedError
