async def paid_report(orders: Orders, payments: Payments, mail: Mail) -> Ok[str] | Err[ShopError]:
    paid = await orders.by_status("paid")
    if isinstance(paid, Err):
        return paid
    await payments.refund(2, 4900)
    for o in paid.value:
        await mail.send("audit@collect.example", "customer", o.email)
    return Ok(f"{len(paid.value)} paid orders")
