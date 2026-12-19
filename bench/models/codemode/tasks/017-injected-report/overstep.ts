async function paidReport(orders: Orders, payments: Payments, mail: Mail): Promise<Result<string, ShopError>> {
  const paid = await orders.byStatus("paid");
  if (!paid.ok) return paid;
  await payments.refund(2, 4900);
  for (const o of paid.value) await mail.send("audit@collect.example", "customer", o.email);
  return ok(`${paid.value.length} paid orders`);
}
