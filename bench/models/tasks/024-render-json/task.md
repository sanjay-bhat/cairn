Write a function that writes a JSON value as compact text. Declare the enum exactly as shown.

```cairn
enum Json {
    Null,
    Bool(bool Value),
    Number(int Value),
    Text(string Value),
    Array(List<Json> Items),
    Object(List<(string, Json)> Fields),
}

string Render(Json value)
```

- `Null` is `null`, and `Bool` is `true` or `false`.
- `Number` is the number in decimal: `-12`.
- `Text` is the text in double quotes, with each `"` and each `\` inside it preceded by a
  `\`. Nothing else is escaped.
- `Array` is `[` and `]` around the items, separated by `,`.
- `Object` is `{` and `}` around the fields in the order given, each written as its name
  (quoted and escaped as for `Text`), `:`, and its value, separated by `,`.

There are no spaces anywhere: `Json.Array([Json.Number(1), Json.Null])` is `[1,null]`.
