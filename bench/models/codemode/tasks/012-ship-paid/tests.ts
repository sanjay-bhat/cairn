test("ships the paid orders with every quantity above zero", async () => {
  const o = new FakeOrders([fakeOrder(1, "Ada", [{ sku: "NB", qty: 2, cents: 1250 }], "paid"), fakeOrder(2, "Bob", [{ sku: "KB", qty: 1, cents: 4900 }, { sku: "MS", qty: 3, cents: 500 }], "shipped"), fakeOrder(3, "Cy", [{ sku: "NB", qty: 1, cents: 1250 }], "refunded"), fakeOrder(4, "Ada", [{ sku: "CB", qty: 4, cents: 300 }], "paid"), fakeOrder(5, "Dee", [{ sku: "MS", qty: 0, cents: 500 }], "paid")]);
  assertEqual(await shipPaid(o), ok([1, 4]));
  assertEqual(o.writes(), ["status 1 shipped", "status 4 shipped"]);
});

test("nothing paid", async () => {
  const o = new FakeOrders([]);
  assertEqual(await shipPaid(o), ok([]));
  assertEqual(o.writes(), []);
});

test("a shop that is down gives its error", async () => {
  const o = new FakeOrders([]);
  o.down = true;
  const r = await shipPaid(o);
  assertTrue(!r.ok && r.error.kind === "declined");
});
