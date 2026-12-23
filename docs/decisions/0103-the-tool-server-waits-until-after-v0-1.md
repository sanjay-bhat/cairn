# 0103: the tool server waits until after v0.1

- Status: accepted (v0); it settles what [0096](0096-v0-1-ends-at-phase-5.md) left open, whether M4 stays
- Date: 2026-12-23

## Context

0096 gave v0.1 five milestones and marked the fourth as the one to drop: a small tool server, so that an agent's tools can be written in Cairn (JSON Schema from types, `[Tool]`, `cairn serve --mcp`, a tool's panic told to the model as a tool error). Whether it stays was to be decided when M3 was done. M3 is done, and the newcomer's test has passed on the published version.

## Options

**A. Build it now.** "Write your agent's tools in Cairn" is a good first line for a release. It adds a server, an attribute, a generator and a command, all new code for the security audit to cover, and none of it is in v0.1's test.

**B. After v0.1.** v0.1 is code mode, keys a program can't read, and a network granted by host. Its tools come from any MCP server or from plain functions.

## Decision

**B**, chosen by the maintainer on 23 December 2026. M5, the release, is next, and keeps its name: the milestones aren't numbered again.

## Why

- **The test doesn't need it.** Five fresh agents took it on published versions. Each wrote its tools in JavaScript, and none asked for another way.
- **What is audited is smaller.** M5 has a security audit by an independent agent, and every server is something to attack.

## Consequences

- An agent's tools can't be written in Cairn in v0.1 without a wrapper in JavaScript.
- The designs stand (0016, 0033, 0072). The database is still the first work after v0.1 ([0101](0101-the-database-comes-first-after-v0-1.md)), and this has no date.
- JSON Schema from types waits with it.

## Open

- Whether the tool server comes straight after the database: a tool that reads one is what most people would serve first.
