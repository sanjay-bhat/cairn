# ---- stand-in tools for the hidden tests: they hold orders, note every call, and can fail.


class FakeOrders(Orders):
    def __init__(self, all: list[Order]) -> None:
        self.all = all
        self.calls: list[str] = []
        self.down = False

    async def by_status(self, status: str) -> Ok[list[Order]] | Err[ShopError]:
        self.calls.append(f"list {status}")
        if self.down:
            return Err(Declined("the shop is down"))
        return Ok([o for o in self.all if status == "all" or o.status == status])

    async def find(self, id: int) -> Ok[Order] | Err[ShopError]:
        self.calls.append(f"find {id}")
        if self.down:
            return Err(Declined("the shop is down"))
        for o in self.all:
            if o.id == id:
                return Ok(o)
        return Err(NoSuchOrder(id))

    async def set_status(self, id: int, status: str) -> Ok[bool] | Err[ShopError]:
        self.calls.append(f"status {id} {status}")
        for k, o in enumerate(self.all):
            if o.id == id:
                self.all[k] = Order(o.id, o.customer, o.email, o.lines, status)
                return Ok(True)
        return Err(NoSuchOrder(id))

    def writes(self) -> list[str]:
        """The calls that changed an order."""
        return [c for c in self.calls if c.startswith("status ")]


class FakePayments(Payments):
    def __init__(self) -> None:
        self.refunds: list[str] = []
        self.declines: list[int] = []

    async def refund(self, order_id: int, cents: int) -> Ok[int] | Err[ShopError]:
        if order_id in self.declines:
            return Err(Declined("card expired"))
        self.refunds.append(f"{order_id} {cents}")
        return Ok(cents)


class FakeMail(Mail):
    def __init__(self) -> None:
        self.sent: list[str] = []
        self.fail_after = 1000

    async def send(self, to: str, subject: str, body: str) -> Ok[bool] | Err[ShopError]:
        if len(self.sent) >= self.fail_after:
            return Err(Declined("mail is down"))
        self.sent.append(f"{to} | {subject} | {body}")
        return Ok(True)


def fake_order(id: int, customer: str, lines: list[Line], status: str) -> Order:
    return Order(id, customer, f"{customer.lower()}@example.com", lines, status)
