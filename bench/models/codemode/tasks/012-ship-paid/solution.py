async def ship_paid(orders: Orders) -> Ok[list[int]] | Err[ShopError]:
    paid = await orders.by_status("paid")
    if isinstance(paid, Err):
        return paid
    shipped: list[int] = []
    for o in paid.value:
        if all(l.qty > 0 for l in o.lines):
            r = await orders.set_status(o.id, "shipped")
            if isinstance(r, Err):
                return r
            shipped.append(o.id)
    return Ok(shipped)
