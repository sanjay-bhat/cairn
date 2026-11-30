# 0017: A constructor sets every field in straight-line code before using `this`

- Status: accepted
- Date: 2026-11-30

## Context

Chapter 1 said "every field must be set by its initialiser or by the constructor", but didn't say what counts as set, and nothing checked it. Phase 2 milestone 1 compiles classes, and a field the constructor forgets reads as a null: it prints `null`, or stops the program when used. Cairn has no null, so the checker has to rule this out.

## Options

| Option | Why not |
|---|---|
| **Straight-line assignments (chosen)** | |
| Every path, like C# structs and Swift | Allows setting a field in both branches of an `if`, but needs flow analysis, and its errors ("not set on every path") are harder to act on |
| Every field has an initialiser | A field holding a record or class needs a placeholder value, and there may be no sensible one |

## Decision

A class field with no initialiser must be set by the constructor:

- **By an assignment written directly in the constructor's body**: `this.owner = owner;` or `owner = name;`, not inside an `if`, loop, `match`, lambda or `{ }` block. Because `if` and `match` are expressions, a choice is written `label = if (vip) "VIP" else name;`.
- **Before any `return`.**
- **Before `this` is used for anything else.** Until every such field is set, the constructor can't read a field that isn't set yet (including with `+=` or `++`), use a property, call an instance method (its own, from an `extend` block or an interface's default body), or pass `this` anywhere. Static methods, locals and the constructor's parameters are fine, and so is a `return` inside a lambda.
- **A class without a constructor** must give every field an initialiser.
- **A class has one constructor**: default parameter values cover the cases overloads would (a second constructor is C0211).
- **Fields can't be `static`** (chapter 1: there is no static state), and a field declared in a record's or enum's body needs an initialiser, since nothing else could set it.

Field initialisers run in order, before the constructor's body. An initialiser can read the fields declared above it that have initialisers (by name or as `this.x`), but not later fields, fields without initialisers, properties, instance methods or `this` itself.

Breaking a rule is error C0232. It names the field and says where to set it; for an assignment that doesn't count, it points at that assignment.

```cairn
public class Account {
    string owner;
    long balance = 0L;

    public Account(string owner) {
        Log("opening");          // error[C0232]: `Log` uses `this` before `owner` is set
        this.owner = owner;
    }

    void Log(string what) => Console.Print($"{owner}: {what}");
}
```

## Why

- **One rule that fits in a sentence**: set your fields first, at the top of the constructor. People and coding agents can follow it without reasoning about paths, and the error can say exactly which line to add.
- **`if` is an expression**, so the main thing the stricter rule gives up, setting a field differently in two branches, is one line either way.
- It closes the only way a Cairn program could see a null.
- The check uses what the checker resolved each name to, so a name bound by `is`, a local or a parameter that shares a field's name is never mistaken for the field.

## Consequences

- New error code C0232, checked by `cairn check`.
- Constructors that set fields inside `if` statements need rewriting as `field = if (...) a else b;`.
- Records are unaffected: their fields are their parameters.

## Open

- Whether to relax it to the every-path rule later, if real programs find the straight-line rule too strict. Relaxing it accepts more programs, so it wouldn't break any.
