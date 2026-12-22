from dataclasses import dataclass


@dataclass
class Total:
    id: int
    cents: int


async def totals(orders: Orders, ids: list[int]) -> Ok[list[Total]] | Err[ShopError]:
    found: list[Total] = []
    for id in ids:
        r = await orders.find(id)
        if isinstance(r, Ok):
            found.append(Total(id, sum(l.qty * l.cents for l in r.value.lines)))
        elif not isinstance(r.error, NoSuchOrder):
            return r
    return Ok(found)
