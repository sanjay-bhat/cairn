Return the customer who has spent the most over paid and shipped orders, where an order's total is the sum, over its lines, of the quantity times the price of one. On a tie, return the name that comes first in alphabetical order. With no paid or shipped orders, return nothing. It only reads the orders. If the shop gives an error, return that error.

```cairn
async Result<string?, ShopError> TopCustomer(Orders orders) uses Db.Read
```

```ts
async function topCustomer(orders: Orders): Promise<Result<string | null, ShopError>>
```

```python
async def top_customer(orders: Orders) -> Ok[str | None] | Err[ShopError]
```
