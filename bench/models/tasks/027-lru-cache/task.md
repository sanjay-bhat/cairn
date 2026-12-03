Write a class for a least-recently-used cache from strings to numbers.

```cairn
LruCache(int capacity)              // the constructor; capacity is at least 1
int? Get(string key)                // the value, or None
void Put(string key, int value)     // adds the key, or replaces its value
int Count                           // a property: how many keys it holds
```

`Get` of a key it holds, and `Put` of any key, make that key the most recently used. When
`Put` adds a new key and the cache already holds `capacity` keys, it first removes the key
used least recently. Replacing the value of a key it holds never removes another key.
