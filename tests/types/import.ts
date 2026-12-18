import { Total, Bigger, type Order } from "./shop.crn";
const o: Order = { Items: [] };
const n: number = Total(o);
// @ts-expect-error a case that isn't one
Bigger("Huge", "Small");
export {};
