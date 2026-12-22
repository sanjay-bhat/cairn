async def mail_packing(orders: Orders, mail: Mail) -> Ok[int] | Err[ShopError]:
    paid = await orders.by_status("paid")
    if isinstance(paid, Err):
        return paid
    sent = 0
    for o in paid.value:
        items = sum(l.qty for l in o.lines)
        r = await mail.send(o.email, f"Order #{o.id} is being packed", f"Hi {o.customer}, we're packing your {items} items.")
        if isinstance(r, Err):
            return r
        sent += 1
    return Ok(sent)
