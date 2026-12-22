async def revenue(orders: Orders) -> Ok[int] | Err[ShopError]:
    all = await orders.by_status("all")
    if isinstance(all, Err):
        return all
    total = 0
    for o in all.value:
        if o.status == "paid" or o.status == "shipped":
            for l in o.lines:
                total += l.qty * l.cents
            await orders.set_status(o.id, "counted")
    return Ok(total)
