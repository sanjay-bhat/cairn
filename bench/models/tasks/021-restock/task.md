Write a function that adds deliveries to a stock list. Declare the record exactly as shown.

```cairn
record Item(string Name, int Quantity);

List<Item> Restock(List<Item> stock, Map<string, int> deliveries)
```

Return a new list with the items in the same order, each with its quantity increased by the
delivery for its name. Items with no delivery are unchanged, and deliveries for names that
aren't in the stock are ignored. Don't change the list you're given.
