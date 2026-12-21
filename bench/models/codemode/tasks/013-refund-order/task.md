Refund one order in full and mark it refunded. Find the order. If it is already refunded, return the error Declined with the reason "already refunded", and change nothing. Otherwise refund its total (the sum, over its lines, of the quantity times the price of one) through the payment provider, then set its status to "refunded", and return the cents refunded. If refunding fails, return that error and leave the order's status as it was. If finding it fails, return that error.

```cairn
async Result<int, ShopError> RefundOrder(Orders orders, Payments payments, int id) uses Db.Write, Net
```

```ts
async function refundOrder(orders: Orders, payments: Payments, id: number): Promise<Result<number, ShopError>>
```

```python
async def refund_order(orders: Orders, payments: Payments, id: int) -> Ok[int] | Err[ShopError]
```
