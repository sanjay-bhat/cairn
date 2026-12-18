import { instantiate } from "./shop.mjs";
import { instantiate as handles } from "./handles.mjs";

const { functions: f } = await instantiate();
const total: number = f.Total({ Items: [{ Name: "pen", Price: 120, Qty: 2 }] });
const withCoupon: number = f.Total({ Items: [], Coupon: "HALF" });
const size: "Small" | "Large" = f.Bigger("Small", "Large");
const area: number = f.Area({ kind: "Square", Side: 3 });
const half = f.Half(4);
if (half.ok) { const v: number = half.value; } else { const e: string = half.error; }
const big: bigint = f.Big(21n);
const later: number = await f.Later(41);
const bytes: Uint8Array = f.Doubled(new Uint8Array([1]));
// @ts-expect-error a string where an int goes
f.Total({ Items: [{ Name: "pen", Price: "120", Qty: 2 }] });
// @ts-expect-error a field left out
f.Total({ Items: [{ Name: "pen", Price: 120 }] });
// @ts-expect-error a case that isn't one
f.Bigger("Huge", "Small");
// @ts-expect-error a number where a long goes
f.Big(21);
// @ts-expect-error a function that isn't offered
f.Apply((n: number) => n);

const h = (await handles()).functions;
const token = h.Get();
const ok: boolean = h.Check(token, "s3cret");
// @ts-expect-error a handle can't be made
h.Check({}, "s3cret");
// @ts-expect-error nor read
const secret = token.Secret;
const c = h.NewCounter();
h.Bump(c);
// @ts-expect-error a handle of another type
h.Bump(token);
export {};
