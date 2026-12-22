test("the biggest spender", async () => {
  const o = new FakeOrders([fakeOrder(1, "Ada", [{ sku: "NB", qty: 2, cents: 1250 }], "paid"), fakeOrder(2, "Bob", [{ sku: "KB", qty: 1, cents: 4900 }, { sku: "MS", qty: 3, cents: 500 }], "shipped"), fakeOrder(3, "Cy", [{ sku: "NB", qty: 1, cents: 1250 }], "refunded"), fakeOrder(4, "Ada", [{ sku: "CB", qty: 4, cents: 300 }], "paid"), fakeOrder(5, "Dee", [{ sku: "MS", qty: 0, cents: 500 }], "paid")]);
  assertEqual(await topCustomer(o), ok("Bob"));
});

test("a tie goes to the first name alphabetically", async () => {
  const o = new FakeOrders([fakeOrder(1, "Zed", [{ sku: "A", qty: 1, cents: 1000 }], "paid"), fakeOrder(2, "Amy", [{ sku: "B", qty: 2, cents: 500 }], "shipped"), fakeOrder(3, "Max", [{ sku: "C", qty: 1, cents: 9000 }], "refunded")]);
  assertEqual(await topCustomer(o), ok("Amy"));
});

test("nobody has spent anything", async () => {
  const o = new FakeOrders([fakeOrder(3, "Max", [{ sku: "C", qty: 1, cents: 9000 }], "refunded")]);
  assertEqual(await topCustomer(o), ok(null));
});
