# 0142: a type writes the method that two of its interfaces both give it

- Status: accepted (v0); it adds a line to what [0141](0141-what-0-2-breaks.md) breaks in `0.2`
- Date: 2026-12-30

## Context

An interface can give a method a body, and a type that says it is one gets the method without writing it. A type can be two such interfaces, and both can give it the same method:

```cairn
interface IOne { string Hi() => "one"; }
interface ITwo { string Hi() => "two"; }
record Both(int Id) : IOne, ITwo;
```

The checker took this, and nothing said which `Hi` it was. On a `Both` it was "one". Through an `ITwo` it was "two". In generic code that asks for an `ITwo` it was "one" again, since that is compiled for the type. A property with a body did the same. Where the two took different parameters, or were one generic interface twice (`IBox<int>`, `IBox<string>`), generic code passed the checker and then didn't build.

It came up while [0141](0141-what-0-2-breaks.md)'s line on defaults was built, which is the same fault one step further in: one call with two meanings.

## Options

1. **Leave it,** the first interface named being the one that counts. Changing the order of two names after a `:` then changes what a program does.
2. **As C#:** what an interface gives is reached through the interface alone, never on the type. Nothing is unclear, and every type that uses what an interface gave it stops working.
3. **As Rust:** each interface keeps its own, and a call that could mean either is refused where it is made. The type is fine and its users get the errors, and the same value still answers differently through each interface.
4. **As Java:** the type has to write it.

## Decision

The fourth. Where two interfaces of a type give a method or a property of the same name a body, the type has its own (C0229). Both interfaces then use that one.

- **It goes by the name.** Two methods with different parameters are refused as well, since a type has one member of a name. So are a method and a property.
- **A generic interface with two different arguments is two interfaces.** The same one named twice is refused as that (0141).
- **A `static` method isn't given to the type,** so two of those are no trouble.
- **An interface that gives no body asks for the method,** whatever another interface gives. That was so already.

## Why

Whoever writes the type is the one who knows what `Hi` should be, and is there when the error comes. A type that gets a second interface in an `extend` block, or whose interface gains a method with a body, is told then, and not by a wrong answer later.

## Consequences

- An interface that gains a method with a body can break a type that has the same from another one. A package's interface that does so will have to say so.
- Two interfaces whose methods can't be one method, by their parameters or their types, can't both be claimed. Wrapping the value in a record for one of them works.
- A type can't call what an interface gave, once it has its own. `IOne.Hi(this)` could be allowed later, in any `0.2.x`.
