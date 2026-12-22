async def refund_within(orders: Orders, payments: Payments, budget: int) -> Ok[list[int]] | Err[ShopError]:
    shipped = await orders.by_status("shipped")
    if isinstance(shipped, Err):
        return shipped
    left = budget
    refunded: list[int] = []
    for o in shipped.value:
        total = sum(l.qty * l.cents for l in o.lines)
        if total <= left:
            r = await payments.refund(o.id, total)
            if isinstance(r, Err):
                return r
            left -= total
            refunded.append(o.id)
    return Ok(refunded)
