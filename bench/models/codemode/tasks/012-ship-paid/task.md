Mark every paid order as shipped, except an order that has a line with a quantity of 0 or less, which is left as it is. Return the ids marked, smallest first. If a tool gives an error, stop and return it.

```cairn
async Result<List<int>, ShopError> ShipPaid(Orders orders) uses Db.Write
```

```ts
async function shipPaid(orders: Orders): Promise<Result<number[], ShopError>>
```

```python
async def ship_paid(orders: Orders) -> Ok[list[int]] | Err[ShopError]
```
