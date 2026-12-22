test("totals in the ids' order, the missing left out", async () => {
  const o = new FakeOrders([fakeOrder(1, "Ada", [{ sku: "NB", qty: 2, cents: 1250 }], "paid"), fakeOrder(2, "Bob", [{ sku: "KB", qty: 1, cents: 4900 }, { sku: "MS", qty: 3, cents: 500 }], "shipped"), fakeOrder(3, "Cy", [{ sku: "NB", qty: 1, cents: 1250 }], "refunded"), fakeOrder(4, "Ada", [{ sku: "CB", qty: 4, cents: 300 }], "paid"), fakeOrder(5, "Dee", [{ sku: "MS", qty: 0, cents: 500 }], "paid")]);
  assertEqual(await totals(o, [4, 9, 2, 5]), ok([{ id: 4, cents: 1200 }, { id: 2, cents: 6400 }, { id: 5, cents: 0 }]));
});

test("no ids", async () => {
  assertEqual(await totals(new FakeOrders([]), []), ok([]));
});

test("another error stops it", async () => {
  const o = new FakeOrders([]);
  o.down = true;
  const r = await totals(o, [1]);
  assertTrue(!r.ok && r.error.kind === "declined");
});
