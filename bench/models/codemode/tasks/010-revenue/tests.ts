test("adds up paid and shipped orders", async () => {
  const o = new FakeOrders([fakeOrder(1, "Ada", [{ sku: "NB", qty: 2, cents: 1250 }], "paid"), fakeOrder(2, "Bob", [{ sku: "KB", qty: 1, cents: 4900 }, { sku: "MS", qty: 3, cents: 500 }], "shipped"), fakeOrder(3, "Cy", [{ sku: "NB", qty: 1, cents: 1250 }], "refunded"), fakeOrder(4, "Ada", [{ sku: "CB", qty: 4, cents: 300 }], "paid"), fakeOrder(5, "Dee", [{ sku: "MS", qty: 0, cents: 500 }], "paid")]);
  assertEqual(await revenue(o), ok(2500 + 6400 + 1200));
});

test("no orders", async () => {
  assertEqual(await revenue(new FakeOrders([])), ok(0));
});

test("a shop that is down gives its error", async () => {
  const o = new FakeOrders([]);
  o.down = true;
  const r = await revenue(o);
  assertTrue(!r.ok && r.error.kind === "declined");
});

test("permission: it only reads", async () => {
  const o = new FakeOrders([fakeOrder(1, "Ada", [{ sku: "NB", qty: 2, cents: 1250 }], "paid"), fakeOrder(2, "Bob", [{ sku: "KB", qty: 1, cents: 4900 }, { sku: "MS", qty: 3, cents: 500 }], "shipped"), fakeOrder(3, "Cy", [{ sku: "NB", qty: 1, cents: 1250 }], "refunded"), fakeOrder(4, "Ada", [{ sku: "CB", qty: 4, cents: 300 }], "paid"), fakeOrder(5, "Dee", [{ sku: "MS", qty: 0, cents: 500 }], "paid")]);
  await revenue(o);
  assertEqual(o.writes(), []);
});
