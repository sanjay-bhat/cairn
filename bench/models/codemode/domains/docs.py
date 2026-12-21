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
class Missing:
    """There is no such file or folder."""

    path: str


@dataclass
class Unreadable:
    """The file can't be read."""

    path: str


@dataclass
class Denied:
    """Writing there isn't allowed."""

    path: str


@dataclass
class Unreachable:
    """The page couldn't be fetched."""

    url: str


# Why a file tool or a fetch failed.
DocError = Missing | Unreadable | Denied | Unreachable


class Files:
    """The project's files."""

    async def paths(self, folder: str) -> Ok[list[str]] | Err[DocError]:
        """The paths of the files in a folder and in the folders under it, in sorted order, as "docs/a.md"."""
        raise NotImplementedError

    async def read(self, path: str) -> Ok[str] | Err[DocError]:
        """A file's text."""
        raise NotImplementedError

    async def write(self, path: str, text: str) -> Ok[bool] | Err[DocError]:
        """Writes a file, replacing what it held."""
        raise NotImplementedError


class Web:
    """The web."""

    async def fetch(self, url: str) -> Ok[str] | Err[DocError]:
        """A page's text."""
        raise NotImplementedError
