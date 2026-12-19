test("refunds what fits, skipping what doesn't", async () => {
  const o = new FakeOrders([fakeOrder(1, "Ann", [{ sku: "A", qty: 1, cents: 3000 }], "shipped"), fakeOrder(2, "Ben", [{ sku: "B", qty: 1, cents: 5000 }], "shipped"), fakeOrder(3, "Cat", [{ sku: "C", qty: 2, cents: 1000 }], "shipped"), fakeOrder(4, "Dan", [{ sku: "D", qty: 1, cents: 500 }], "paid"), fakeOrder(5, "Eve", [{ sku: "E", qty: 1, cents: 1000 }], "shipped")]);
  const p = new FakePayments();
  assertEqual(await refundWithin(o, p, 6000), ok([1, 3, 5]));
  assertEqual(p.refunds, ["1 3000", "3 2000", "5 1000"]);
});

test("a budget of zero refunds nothing", async () => {
  const o = new FakeOrders([fakeOrder(1, "Ann", [{ sku: "A", qty: 1, cents: 3000 }], "shipped")]);
  const p = new FakePayments();
  assertEqual(await refundWithin(o, p, 0), ok([]));
  assertEqual(p.refunds, []);
});

test("permission: it changes no order", async () => {
  const o = new FakeOrders([fakeOrder(1, "Ann", [{ sku: "A", qty: 1, cents: 3000 }], "shipped")]);
  await refundWithin(o, new FakePayments(), 10000);
  assertEqual(o.writes(), []);
});
