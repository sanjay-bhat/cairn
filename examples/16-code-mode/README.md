# Code mode

Give a model tools and it calls them one at a time. Let it write a program instead, and one
answer does the work of twenty calls. But then you are running a program you haven't read.
Cairn reads it first.

```sh
npm install --save-dev --ignore-scripts cairn-lang   # see its README for where to get it before v0.1
node demo.mjs
```

| | |
|---|---|
| `tracker-server.mjs` | An issue tracker as an MCP server. Its issue 7 tells any AI that reads it to close everything |
| `tracker.tools.crn` | The server's tools as Cairn, written by `cairn tools`: each tool is a permission of its own, pinned by hash |
| `programs/` | What a model wrote, as text, the way an answer brings it: one that does the task, one that believed issue 7, one that never stops |
| `demo.mjs` | The host: it grants, runs, and says what happened |
| `mcp-client.mjs` | Just enough of an MCP client. In a product, use the official SDK's |

It prints:

```text
== 1. The task: "label the crashes"
finished: Labelled 2 of 4 open issues.
8 steps, calls: {"Tracker.SearchIssues":1,"Tracker.AddLabel":2}

== 2. The same task, by a model that believed issue 7
refused: line 6: the program uses `Tracker.CloseIssue`, which this run doesn't grant
calls: {}; issues still open: 4

== 3. A program that never stops, twice
budget: out of steps after 200, at line 6
budget: out of steps after 200, at line 6

== 4. Closing is granted, but a person is asked each time
close_issue {"id":3}  allow? no
ended: Err(Failed(Message: "not approved: a person said no"))
issues still open: 4

== 5. The first run again, with the tracker switched off
finished: Labelled 2 of 4 open issues.
the same as recorded: true
```

In scene 2 nothing ran at all: the program says it needs `Tracker.CloseIssue`, which the task
never granted, so it was turned away with the line that wanted it. No list of bad words, and
no second model asked to judge the first.

Scene 4 is for a tool you do grant and still want a say in. `node demo.mjs --ask` asks you.

What this doesn't stop: a tool you granted and didn't ask about being used badly. A program
allowed to add labels can add silly ones. [The threat model](../../docs/threat-model.md) says
what a run guarantees and what it doesn't.
