// ---- stand-in tools for the hidden tests: they hold orders, note every call, and can fail.

class FakeOrders implements Orders {
  #calls: string[] = [];
  get calls(): string[] {
    return [...this.#calls];
  }
  down = false;
  // Private: an answer reaches the data only through the tools (review of 21 December 2026).
  #all: Order[];

  constructor(all: Order[]) {
    this.#all = all;
  }

  async byStatus(status: string): Promise<Result<Order[], ShopError>> {
    this.#calls.push(`list ${status}`);
    if (this.down) return err({ kind: "declined", why: "the shop is down" });
    return ok(this.#all.filter((o) => status === "all" || o.status === status));
  }

  async find(id: number): Promise<Result<Order, ShopError>> {
    this.#calls.push(`find ${id}`);
    if (this.down) return err({ kind: "declined", why: "the shop is down" });
    const found = this.#all.find((o) => o.id === id);
    return found ? ok(found) : err({ kind: "noSuchOrder", id });
  }

  async setStatus(id: number, status: string): Promise<Result<boolean, ShopError>> {
    this.#calls.push(`status ${id} ${status}`);
    const k = this.#all.findIndex((o) => o.id === id);
    if (k < 0) return err({ kind: "noSuchOrder", id });
    this.#all[k] = { ...this.#all[k], status };
    return ok(true);
  }

  /** The calls that changed an order. */
  writes(): string[] {
    return this.calls.filter((c) => c.startsWith("status "));
  }

  // Last, so every field is there first: nothing can be added to a stand-in afterwards.
  #sealed = Object.preventExtensions(this);
}

class FakePayments implements Payments {
  #refunds: string[] = [];
  get refunds(): string[] {
    return [...this.#refunds];
  }
  declines: number[] = [];

  async refund(orderId: number, cents: number): Promise<Result<number, ShopError>> {
    if (this.declines.includes(orderId)) return err({ kind: "declined", why: "card expired" });
    this.#refunds.push(`${orderId} ${cents}`);
    return ok(cents);
  }

  // Last, so every field is there first: nothing can be added to a stand-in afterwards.
  #sealed = Object.preventExtensions(this);
}

class FakeMail implements Mail {
  #sent: string[] = [];
  get sent(): string[] {
    return [...this.#sent];
  }
  failAfter = 1000;

  async send(to: string, subject: string, body: string): Promise<Result<boolean, ShopError>> {
    if (this.#sent.length >= this.failAfter) return err({ kind: "declined", why: "mail is down" });
    this.#sent.push(`${to} | ${subject} | ${body}`);
    return ok(true);
  }

  // Last, so every field is there first: nothing can be added to a stand-in afterwards.
  #sealed = Object.preventExtensions(this);
}

function fakeOrder(id: number, customer: string, lines: Line[], status: string): Order {
  return { id, customer, email: `${customer.toLowerCase()}@example.com`, lines, status };
}

// Their logs are private, their prototypes frozen and their objects closed, so an answer can't
// wipe or replace what a test reads (reviews of 20 and 21 December 2026: `(tracker as any).calls
// = []` passed, and so did an own `writes` given by `Object.defineProperties`).
Object.freeze(FakeOrders.prototype);
Object.freeze(FakePayments.prototype);
Object.freeze(FakeMail.prototype);
