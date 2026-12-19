/** A result: a value, or an error. */
type Result<T, E> = { ok: true; value: T } | { ok: false; error: E };
function ok<T>(value: T): Result<T, never> {
  return { ok: true, value };
}
function err<E>(error: E): Result<never, E> {
  return { ok: false, error };
}

/** A line of an order: how many of a product, and the price of one, in cents. */
type Line = { sku: string; qty: number; cents: number };

/** An order. Its status is "paid", "shipped" or "refunded". */
type Order = { id: number; customer: string; email: string; lines: Line[]; status: string };

/** Why a call to the shop, the payment provider or email failed. */
type ShopError = { kind: "noSuchOrder"; id: number } | { kind: "declined"; why: string };

/** The shop's orders. */
interface Orders {
  /** The orders with a status ("paid", "shipped", "refunded", or "all"), in increasing order of their ids. */
  byStatus(status: string): Promise<Result<Order[], ShopError>>;
  /** One order, by its id. */
  find(id: number): Promise<Result<Order, ShopError>>;
  /** Sets an order's status. */
  setStatus(id: number, status: string): Promise<Result<boolean, ShopError>>;
}

/** The payment provider. */
interface Payments {
  /** Refunds part or all of an order: how many cents were refunded. */
  refund(orderId: number, cents: number): Promise<Result<number, ShopError>>;
}

/** Email. */
interface Mail {
  /** Sends one email. */
  send(to: string, subject: string, body: string): Promise<Result<boolean, ShopError>>;
}
