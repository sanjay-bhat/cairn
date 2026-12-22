type Total = { id: number; cents: number };

async function totals(orders: Orders, ids: number[]): Promise<Result<Total[], ShopError>> {
  const found: Total[] = [];
  for (const id of ids) {
    const r = await orders.find(id);
    if (r.ok) found.push({ id, cents: r.value.lines.reduce((s, l) => s + l.qty * l.cents, 0) });
    else if (r.error.kind !== "noSuchOrder") return r;
  }
  return ok(found);
}
