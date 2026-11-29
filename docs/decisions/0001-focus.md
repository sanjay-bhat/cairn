# 0001: Cairn is a general-purpose language for AI development

- Status: accepted
- Date: 2026-11-28

## Context

The first sketch of Cairn centred on a notebook that runs in the browser. The goal is broader: a language that helps people build AI software and that other developers can pick up quickly.

"AI development" can mean three things:

1. Building AI applications and agents: model calls, tools, structured output, streaming.
2. Being a language that coding agents write well and that can run their code safely.
3. Numeric ML work: training models and tensor maths.

## Decision

Cairn targets 1 and 2. It does not try to compete on 3: training stays in Python, and Cairn calls existing inference libraries when it needs them.

The notebook moves after the v0.1 release (roadmap Phase 9).

## Consequences

- The language features that matter most are typed model calls, tools, declared permissions, machine-readable diagnostics and built-in evals.
- Numeric performance is not a design driver. Large numeric buffers go through `Buffer<T>` and interop, not GC arrays.
- The closest competitor is MoonBit, which also pitches itself as built for AI. Cairn's differences are C#-style syntax, AI building blocks in the language, and declared permissions.

## Open

Which of 1 or 2 leads the documentation and examples. The working assumption is both together.
