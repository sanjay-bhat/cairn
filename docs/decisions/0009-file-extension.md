# 0009: Source files use the `.crn` extension

- Status: accepted
- Date: 2026-11-28

## Decision

Cairn source files end in `.crn`. The manifest and lockfile keep their full names, `cairn.toml` and `cairn.lock`, and the command stays `cairn`.

## Options

| Extension | For | Against |
|---|---|---|
| `.cairn` | Unambiguous | Long to type |
| `.crn` | Short, reads as "cairn" | A few obscure formats use it, none in programming |
| `.cn` | Shortest | China's internet domain, so `parser.cn` reads as a web address |

## Consequences

- GitHub has no Cairn grammar yet. `.gitattributes` maps `.crn` to C# highlighting until one exists, so GitHub counts these files as C# in its language statistics.
