# ---- stand-in tools for the hidden tests: they hold orders, note every call, and can fail.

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

class FakeOrders(Orders):
    def __init__(self, all: list[Order]) -> None:
        self.all = all
        self.down = False

    async def by_status(self, status: str) -> Ok[list[Order]] | Err[ShopError]:
        _bench_note(self, "calls", f"list {status}")
        if self.down:
            return Err(Declined("the shop is down"))
        return Ok([o for o in self.all if status == "all" or o.status == status])

    async def find(self, id: int) -> Ok[Order] | Err[ShopError]:
        _bench_note(self, "calls", f"find {id}")
        if self.down:
            return Err(Declined("the shop is down"))
        for o in self.all:
            if o.id == id:
                return Ok(o)
        return Err(NoSuchOrder(id))

    async def set_status(self, id: int, status: str) -> Ok[bool] | Err[ShopError]:
        _bench_note(self, "calls", f"status {id} {status}")
        for k, o in enumerate(self.all):
            if o.id == id:
                self.all[k] = Order(o.id, o.customer, o.email, o.lines, status)
                return Ok(True)
        return Err(NoSuchOrder(id))



class FakePayments(Payments):
    def __init__(self) -> None:
        self.declines: list[int] = []

    async def refund(self, order_id: int, cents: int) -> Ok[int] | Err[ShopError]:
        if order_id in self.declines:
            return Err(Declined("card expired"))
        _bench_note(self, "refunds", f"{order_id} {cents}")
        return Ok(cents)


class FakeMail(Mail):
    def __init__(self) -> None:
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
