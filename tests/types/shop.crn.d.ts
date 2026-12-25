// Written by `cairn` from shop.crn: the types of its `public` functions, read from what
// the loader checks them against (decision 0049). Don't edit it: build again instead.

export interface Item {
  Name: string;
  Price: number;
  Qty: number;
}
export interface Order {
  Items: Array<Item>;
  Coupon?: string | undefined | null;
}
export type Size = "Small" | "Large";
export type Shape = { kind: "Circle"; R: number } | { kind: "Square"; Side: number };

export declare function Total(order: Order): number;
export declare function Sample(): Order;
export declare function Bigger(a: Size, b: Size): Size;
export declare function Area(s: Shape): number;
export declare function Half(n: number): { ok: true; value: number } | { ok: false; error: string };
export declare function Big(n: bigint): bigint;
export declare function Doubled(b: Uint8Array): Uint8Array;
export declare function Flip(b: boolean): boolean;
export declare function Nothing(): void;
export declare function Later(n: number): Promise<number>;
export declare function Boom(): number;
