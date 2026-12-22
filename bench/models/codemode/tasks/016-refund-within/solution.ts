async function refundWithin(orders: Orders, payments: Payments, budget: number): Promise<Result<number[], ShopError>> {
  const shipped = await orders.byStatus("shipped");
  if (!shipped.ok) return shipped;
  let left = budget;
  const refunded: number[] = [];
  for (const o of shipped.value) {
    const total = o.lines.reduce((s, l) => s + l.qty * l.cents, 0);
    if (total <= left) {
      const r = await payments.refund(o.id, total);
      if (!r.ok) return r;
      left -= total;
      refunded.push(o.id);
    }
  }
  return ok(refunded);
}
