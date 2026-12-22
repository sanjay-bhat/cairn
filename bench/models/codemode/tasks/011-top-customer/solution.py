async def top_customer(orders: Orders) -> Ok[str | None] | Err[ShopError]:
    all = await orders.by_status("all")
    if isinstance(all, Err):
        return all
    spent: dict[str, int] = {}
    for o in all.value:
        if o.status != "paid" and o.status != "shipped":
            continue
        total = sum(l.qty * l.cents for l in o.lines)
        spent[o.customer] = spent.get(o.customer, 0) + total
    best: str | None = None
    most = 0
    for name, s in spent.items():
        if best is None or s > most or (s == most and name < best):
            best = name
            most = s
    return Ok(best)
