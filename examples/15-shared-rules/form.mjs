// The browser's side: the same `Problems` and `Total` the server runs, asked as the buyer
// types, so the form says what's wrong before anything is sent. What the server answers
// is still what counts: it asks the rules again.
import { Problems, Total } from "./src/order.crn";

const form = document.querySelector("#order");
const problems = document.querySelector("#problems");
const total = document.querySelector("#total");
const placed = document.querySelector("#placed");

// What the form says, as the rules' `Order` (a record crosses as a plain object).
function order() {
  const data = new FormData(form);
  const lines = ["pen", "notebook", "bag"]
    .map((item) => ({ Item: item, Qty: Number(data.get(item) || 0) }))
    .filter((line) => line.Qty !== 0);
  const coupon = String(data.get("coupon") ?? "").trim();
  return { Lines: lines, Coupon: coupon === "" ? undefined : coupon };
}

const dollars = (cents) => `$${(cents / 100).toFixed(2)}`;

function show() {
  const o = order();
  const wrong = Problems(o);
  problems.replaceChildren(...wrong.map((p) => Object.assign(document.createElement("li"), { textContent: p })));
  total.textContent = wrong.length === 0 ? dollars(Total(o)) : "";
  form.querySelector("button").disabled = wrong.length > 0;
}

form.addEventListener("input", show);
form.addEventListener("submit", async (event) => {
  event.preventDefault();
  const answer = await fetch("/order", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(order()) });
  const said = await answer.json();
  placed.textContent = answer.ok ? `Placed: ${dollars(said.total)}` : `Not placed: ${said.problems.join("; ")}`;
});
show();
