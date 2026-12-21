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
class Line:
    """A line of an order: how many of a product, and the price of one, in cents."""

    sku: str
    qty: int
    cents: int


@dataclass
class Order:
    """An order. Its status is "paid", "shipped" or "refunded"."""

    id: int
    customer: str
    email: str
    lines: list[Line]
    status: str


@dataclass
class NoSuchOrder:
    """There is no order with this id."""

    id: int


@dataclass
class Declined:
    """The tool declined, saying why."""

    why: str


# Why a call to the shop, the payment provider or email failed.
ShopError = NoSuchOrder | Declined


class Orders:
    """The shop's orders."""

    async def by_status(self, status: str) -> Ok[list[Order]] | Err[ShopError]:
        """The orders with a status ("paid", "shipped", "refunded", or "all"), in increasing order of their ids."""
        raise NotImplementedError

    async def find(self, id: int) -> Ok[Order] | Err[ShopError]:
        """One order, by its id."""
        raise NotImplementedError

    async def set_status(self, id: int, status: str) -> Ok[bool] | Err[ShopError]:
        """Sets an order's status."""
        raise NotImplementedError


class Payments:
    """The payment provider."""

    async def refund(self, order_id: int, cents: int) -> Ok[int] | Err[ShopError]:
        """Refunds part or all of an order: how many cents were refunded."""
        raise NotImplementedError


class Mail:
    """Email."""

    async def send(self, to: str, subject: str, body: str) -> Ok[bool] | Err[ShopError]:
        """Sends one email."""
        raise NotImplementedError
