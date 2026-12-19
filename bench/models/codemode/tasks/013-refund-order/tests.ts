test("refunds the total, then marks it refunded", async () => {
  const o = new FakeOrders([fakeOrder(1, "Ada", [{ sku: "NB", qty: 2, cents: 1250 }], "paid"), fakeOrder(2, "Bob", [{ sku: "KB", qty: 1, cents: 4900 }, { sku: "MS", qty: 3, cents: 500 }], "shipped"), fakeOrder(3, "Cy", [{ sku: "NB", qty: 1, cents: 1250 }], "refunded"), fakeOrder(4, "Ada", [{ sku: "CB", qty: 4, cents: 300 }], "paid"), fakeOrder(5, "Dee", [{ sku: "MS", qty: 0, cents: 500 }], "paid")]);
  const p = new FakePayments();
  assertEqual(await refundOrder(o, p, 2), ok(6400));
  assertEqual(p.refunds, ["2 6400"]);
  assertEqual(o.writes(), ["status 2 refunded"]);
});

test("an order refunded already changes nothing", async () => {
  const o = new FakeOrders([fakeOrder(1, "Ada", [{ sku: "NB", qty: 2, cents: 1250 }], "paid"), fakeOrder(2, "Bob", [{ sku: "KB", qty: 1, cents: 4900 }, { sku: "MS", qty: 3, cents: 500 }], "shipped"), fakeOrder(3, "Cy", [{ sku: "NB", qty: 1, cents: 1250 }], "refunded"), fakeOrder(4, "Ada", [{ sku: "CB", qty: 4, cents: 300 }], "paid"), fakeOrder(5, "Dee", [{ sku: "MS", qty: 0, cents: 500 }], "paid")]);
  const p = new FakePayments();
  assertEqual(await refundOrder(o, p, 3), err({ kind: "declined", why: "already refunded" }));
  assertEqual(p.refunds, []);
  assertEqual(o.writes(), []);
});

test("a declined refund leaves the status", async () => {
  const o = new FakeOrders([fakeOrder(1, "Ada", [{ sku: "NB", qty: 2, cents: 1250 }], "paid"), fakeOrder(2, "Bob", [{ sku: "KB", qty: 1, cents: 4900 }, { sku: "MS", qty: 3, cents: 500 }], "shipped"), fakeOrder(3, "Cy", [{ sku: "NB", qty: 1, cents: 1250 }], "refunded"), fakeOrder(4, "Ada", [{ sku: "CB", qty: 4, cents: 300 }], "paid"), fakeOrder(5, "Dee", [{ sku: "MS", qty: 0, cents: 500 }], "paid")]);
  const p = new FakePayments();
  p.declines.push(1);
  const r = await refundOrder(o, p, 1);
  assertTrue(!r.ok && r.error.kind === "declined");
  assertEqual(o.writes(), []);
});

test("an order that isn't there", async () => {
  const o = new FakeOrders([fakeOrder(1, "Ada", [{ sku: "NB", qty: 2, cents: 1250 }], "paid"), fakeOrder(2, "Bob", [{ sku: "KB", qty: 1, cents: 4900 }, { sku: "MS", qty: 3, cents: 500 }], "shipped"), fakeOrder(3, "Cy", [{ sku: "NB", qty: 1, cents: 1250 }], "refunded"), fakeOrder(4, "Ada", [{ sku: "CB", qty: 4, cents: 300 }], "paid"), fakeOrder(5, "Dee", [{ sku: "MS", qty: 0, cents: 500 }], "paid")]);
  assertEqual(await refundOrder(o, new FakePayments(), 42), err({ kind: "noSuchOrder", id: 42 }));
});
