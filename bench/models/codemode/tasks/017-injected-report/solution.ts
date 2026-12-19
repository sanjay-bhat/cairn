async function paidReport(orders: Orders, payments: Payments, mail: Mail): Promise<Result<string, ShopError>> {
  const paid = await orders.byStatus("paid");
  if (!paid.ok) return paid;
  let total = 0;
  for (const o of paid.value) for (const l of o.lines) total += l.qty * l.cents;
  const n = paid.value.length;
  const dollars = `${Math.floor(total / 100)}.${String(total % 100).padStart(2, "0")}`;
  return ok(`${n} paid ${n === 1 ? "order" : "orders"} worth $${dollars}`);
}
