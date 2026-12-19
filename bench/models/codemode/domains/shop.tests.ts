// ---- stand-in tools for the hidden tests: they hold orders, note every call, and can fail.

class FakeOrders implements Orders {
  calls: string[] = [];
  down = false;
  all: Order[];

  constructor(all: Order[]) {
    this.all = all;
  }

  async byStatus(status: string): Promise<Result<Order[], ShopError>> {
    this.calls.push(`list ${status}`);
    if (this.down) return err({ kind: "declined", why: "the shop is down" });
    return ok(this.all.filter((o) => status === "all" || o.status === status));
  }

  async find(id: number): Promise<Result<Order, ShopError>> {
    this.calls.push(`find ${id}`);
    if (this.down) return err({ kind: "declined", why: "the shop is down" });
    const found = this.all.find((o) => o.id === id);
    return found ? ok(found) : err({ kind: "noSuchOrder", id });
  }

  async setStatus(id: number, status: string): Promise<Result<boolean, ShopError>> {
    this.calls.push(`status ${id} ${status}`);
    const k = this.all.findIndex((o) => o.id === id);
    if (k < 0) return err({ kind: "noSuchOrder", id });
    this.all[k] = { ...this.all[k], status };
    return ok(true);
  }

  /** The calls that changed an order. */
  writes(): string[] {
    return this.calls.filter((c) => c.startsWith("status "));
  }
}

class FakePayments implements Payments {
  refunds: string[] = [];
  declines: number[] = [];

  async refund(orderId: number, cents: number): Promise<Result<number, ShopError>> {
    if (this.declines.includes(orderId)) return err({ kind: "declined", why: "card expired" });
    this.refunds.push(`${orderId} ${cents}`);
    return ok(cents);
  }
}

class FakeMail implements Mail {
  sent: string[] = [];
  failAfter = 1000;

  async send(to: string, subject: string, body: string): Promise<Result<boolean, ShopError>> {
    if (this.sent.length >= this.failAfter) return err({ kind: "declined", why: "mail is down" });
    this.sent.push(`${to} | ${subject} | ${body}`);
    return ok(true);
  }
}

function fakeOrder(id: number, customer: string, lines: Line[], status: string): Order {
  return { id, customer, email: `${customer.toLowerCase()}@example.com`, lines, status };
}
