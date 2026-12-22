# ---- stand-in tools for the hidden tests: they hold orders, note every call, and can fail.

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

class FakeOrders(Orders):
    def __init__(self, all: list[Order]) -> None:
        self._bench_key: int = _bench_key_for(self)
        self._bench_all = all
        self.down = False

    async def by_status(self, status: str) -> Ok[list[Order]] | Err[ShopError]:
        _bench_note(self, "calls", f"list {status}")
        if self.down:
            return Err(Declined("the shop is down"))
        return Ok([o for o in self._bench_all if status == "all" or o.status == status])

    async def find(self, id: int) -> Ok[Order] | Err[ShopError]:
        _bench_note(self, "calls", f"find {id}")
        if self.down:
            return Err(Declined("the shop is down"))
        for o in self._bench_all:
            if o.id == id:
                return Ok(o)
        return Err(NoSuchOrder(id))

    async def set_status(self, id: int, status: str) -> Ok[bool] | Err[ShopError]:
        _bench_note(self, "calls", f"status {id} {status}")
        for k, o in enumerate(self._bench_all):
            if o.id == id:
                self._bench_all[k] = Order(o.id, o.customer, o.email, o.lines, status)
                return Ok(True)
        return Err(NoSuchOrder(id))



class FakePayments(Payments):
    def __init__(self) -> None:
        self._bench_key: int = _bench_key_for(self)
        self.declines: list[int] = []

    async def refund(self, order_id: int, cents: int) -> Ok[int] | Err[ShopError]:
        if order_id in self.declines:
            return Err(Declined("card expired"))
        _bench_note(self, "refunds", f"{order_id} {cents}")
        return Ok(cents)


class FakeMail(Mail):
    def __init__(self) -> None:
        self._bench_key: int = _bench_key_for(self)
        self.fail_after = 1000

    async def send(self, to: str, subject: str, body: str) -> Ok[bool] | Err[ShopError]:
        if len(_bench_log(self, "sent")) >= self.fail_after:
            return Err(Declined("mail is down"))
        _bench_note(self, "sent", f"{to} | {subject} | {body}")
        return Ok(True)


def fake_order(id: int, customer: str, lines: list[Line], status: str) -> Order:
    return Order(id, customer, f"{customer.lower()}@example.com", lines, status)

def _bench_writes(orders: object) -> list[str]:
    """The calls that changed an order."""
    return [c for c in _bench_log(orders, "calls") if c.startswith("status ")]
