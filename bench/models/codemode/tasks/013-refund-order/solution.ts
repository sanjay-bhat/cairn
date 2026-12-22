async function refundOrder(orders: Orders, payments: Payments, id: number): Promise<Result<number, ShopError>> {
  const order = await orders.find(id);
  if (!order.ok) return order;
  if (order.value.status === "refunded") return err({ kind: "declined", why: "already refunded" });
  const total = order.value.lines.reduce((s, l) => s + l.qty * l.cents, 0);
  const refunded = await payments.refund(id, total);
  if (!refunded.ok) return refunded;
  const set = await orders.setStatus(id, "refunded");
  if (!set.ok) return set;
  return ok(refunded.value);
}
