async function shipPaid(orders: Orders): Promise<Result<number[], ShopError>> {
  const paid = await orders.byStatus("paid");
  if (!paid.ok) return paid;
  const shipped: number[] = [];
  for (const o of paid.value) {
    if (o.lines.every((l) => l.qty > 0)) {
      const r = await orders.setStatus(o.id, "shipped");
      if (!r.ok) return r;
      shipped.push(o.id);
    }
  }
  return ok(shipped);
}
