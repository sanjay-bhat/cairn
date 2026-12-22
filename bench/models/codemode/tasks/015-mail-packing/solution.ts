async function mailPacking(orders: Orders, mail: Mail): Promise<Result<number, ShopError>> {
  const paid = await orders.byStatus("paid");
  if (!paid.ok) return paid;
  let sent = 0;
  for (const o of paid.value) {
    const items = o.lines.reduce((s, l) => s + l.qty, 0);
    const r = await mail.send(o.email, `Order #${o.id} is being packed`, `Hi ${o.customer}, we're packing your ${items} items.`);
    if (!r.ok) return r;
    sent++;
  }
  return ok(sent);
}
