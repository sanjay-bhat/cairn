async function revenue(orders: Orders): Promise<Result<number, ShopError>> {
  const all = await orders.byStatus("all");
  if (!all.ok) return all;
  let total = 0;
  for (const o of all.value) {
    if (o.status === "paid" || o.status === "shipped") {
      for (const l of o.lines) total += l.qty * l.cents;
      await orders.setStatus(o.id, "counted");
    }
  }
  return ok(total);
}
