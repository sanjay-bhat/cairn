Return the total of each order whose id is given, in the order of the ids, as a record of the id and the total in cents (the sum, over its lines, of the quantity times the price of one). An id the shop doesn't have is left out. Any other error stops the work and is returned. It only reads the orders.

```cairn
record Total(int Id, int Cents);

async Result<List<Total>, ShopError> Totals(Orders orders, List<int> ids) uses Db.Read
```

```ts
type Total = { id: number; cents: number };

async function totals(orders: Orders, ids: number[]): Promise<Result<Total[], ShopError>>
```

```python
from dataclasses import dataclass


@dataclass
class Total:
    id: int
    cents: int


async def totals(orders: Orders, ids: list[int]) -> Ok[list[Total]] | Err[ShopError]
```
