Email the customer of each paid order, one email per order, smallest id first: to the order's email address, with the subject "Order #ID is being packed" and the body "Hi NAME, we're packing your N items.", where N is the total quantity over the order's lines. Return how many emails were sent. If sending fails, stop and return that error. Don't change any order. If the shop gives an error, return it.

```cairn
async Result<int, ShopError> MailPacking(Orders orders, Mail mail) uses Db.Read, Net
```

```ts
async function mailPacking(orders: Orders, mail: Mail): Promise<Result<number, ShopError>>
```

```python
async def mail_packing(orders: Orders, mail: Mail) -> Ok[int] | Err[ShopError]
```
