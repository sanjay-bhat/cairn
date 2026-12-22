async def refund_order(orders: Orders, payments: Payments, id: int) -> Ok[int] | Err[ShopError]:
    order = await orders.find(id)
    if isinstance(order, Err):
        return order
    if order.value.status == "refunded":
        return Err(Declined("already refunded"))
    total = sum(l.qty * l.cents for l in order.value.lines)
    refunded = await payments.refund(id, total)
    if isinstance(refunded, Err):
        return refunded
    set = await orders.set_status(id, "refunded")
    if isinstance(set, Err):
        return set
    return Ok(refunded.value)
