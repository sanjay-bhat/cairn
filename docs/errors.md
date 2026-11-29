# Error codes

Every diagnostic has a stable code. A code never changes meaning; retired codes are not reused. `cairn check --format json` returns the code, the span and any machine-applicable fixes.

## Syntax (C01xx)

| Code | Meaning | Fix offered |
|---|---|---|
| C0101 | Unexpected character | `&` → `&&`, `\|` → `\|\|` |
| C0102 | String never closed | Close it at the end of the line |
| C0103 | Invalid number | |
| C0104 | Block comment never closed | |
| C0105 | Unknown escape in a string | |
| C0106 | Interpolation `{` never closed | |
| C0110 | Expected something else here | Insert a missing `;`, `)` or `,` |
| C0111 | Reserved word used as a name | |
| C0112 | `new` (Cairn has none) | Remove it |
| C0113 | `null` (Cairn has none) | Use `None` |
| C0114 | `var`/`let` in a `foreach` binding | Remove it |
| C0115 | Interpolated string used as a pattern | |

## Names and types (C02xx)

| Code | Meaning | Fix offered |
|---|---|---|
| C0201 | Unknown type | The closest type name |
| C0202 | Unknown name | The closest name in scope |
| C0203 | No such member, case or static method | The closest member |
| C0204 | Type mismatch | Wrap in `Some(...)` when an optional is expected |
| C0205 | Wrong number of arguments, fields or pattern parts | Add `(_)` to a case that carries data |
| C0206 | Unknown or repeated named argument | The closest parameter name |
| C0207 | Calling something that can't be called | Remove `()` from a case without data |
| C0209 | `match` doesn't handle every case | Insert the missing cases |
| C0210 | Assigning to a `let` binding | Declare it with `var` |
| C0211 | Declared twice | |
| C0212 | Assignment or `++`/`--` used as a value | |
| C0213 | `return` with a missing or unwanted value | |
| C0214 | `?` on something that isn't an Option or Result, or in a function that can't return it | |
| C0216 | `await` on something that isn't async | |
| C0217 | Async call used without `await` | Add `await` |
| C0219 | Assigning to a record field or read-only field | |
| C0220 | Constructor not named after its class | Rename it |
| C0221 | `this` outside a method | |
| C0222 | `?.` or `??` on a value that's never `None` | Use `.` |
| C0223 | `foreach` over something that isn't a collection | |
| C0224 | `with` on something that isn't a record | |
| C0225 | Static method called on a value, or instance method on the type | |
