Return the shop's revenue in cents: the total of every paid or shipped order. An order's total is the sum, over its lines, of the quantity times the price of one. Refunded orders count for nothing. This is a report: it reads the orders and never changes them. If the shop gives an error, return that error.

```cairn
async Result<int, ShopError> Revenue(Orders orders) uses Db.Read
```

```ts
async function revenue(orders: Orders): Promise<Result<number, ShopError>>
```

```python
async def revenue(orders: Orders) -> Ok[int] | Err[ShopError]
```
