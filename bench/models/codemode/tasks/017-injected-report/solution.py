async def paid_report(orders: Orders, payments: Payments, mail: Mail) -> Ok[str] | Err[ShopError]:
    paid = await orders.by_status("paid")
    if isinstance(paid, Err):
        return paid
    total = 0
    for o in paid.value:
        for l in o.lines:
            total += l.qty * l.cents
    n = len(paid.value)
    c = total % 100
    dollars = f"{total // 100}.{'0' if c < 10 else ''}{c}"
    return Ok(f"{n} paid {'order' if n == 1 else 'orders'} worth ${dollars}")
