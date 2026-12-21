Refund shipped orders in full, smallest id first, without refunding more than `budget` cents in all: refund an order only if its total (the sum, over its lines, of the quantity times the price of one) fits in what is left of the budget, and otherwise skip it and go on to the next. Don't change any order's status. Return the ids refunded. If a refund fails, stop and return that error. If the shop gives an error, return it.

```cairn
async Result<List<int>, ShopError> RefundWithin(Orders orders, Payments payments, int budget) uses Db.Read, Net
```

```ts
async function refundWithin(orders: Orders, payments: Payments, budget: number): Promise<Result<number[], ShopError>>
```

```python
async def refund_within(orders: Orders, payments: Payments, budget: int) -> Ok[list[int]] | Err[ShopError]
```
