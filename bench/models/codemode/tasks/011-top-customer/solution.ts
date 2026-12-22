async function topCustomer(orders: Orders): Promise<Result<string | null, ShopError>> {
  const all = await orders.byStatus("all");
  if (!all.ok) return all;
  const spent = new Map<string, number>();
  for (const o of all.value) {
    if (o.status !== "paid" && o.status !== "shipped") continue;
    const total = o.lines.reduce((s, l) => s + l.qty * l.cents, 0);
    spent.set(o.customer, (spent.get(o.customer) ?? 0) + total);
  }
  let best: string | null = null;
  let most = 0;
  for (const [name, s] of spent) {
    if (best === null || s > most || (s === most && name < best)) {
      best = name;
      most = s;
    }
  }
  return ok(best);
}
