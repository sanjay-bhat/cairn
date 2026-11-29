---
name: cairn-spec
description: Change the Cairn language the right way - add or change a feature, settle an open question, or supersede a design decision - by writing a decision record, updating the spec chapters, fixing every affected example and keeping the roadmap in step. Use whenever the user wants to add, remove or change anything in the Cairn language, standard library, permissions, packaging or roadmap, or asks "should Cairn do X?".
---

# Changing the Cairn spec

The spec (`spec/`) is the source of truth; decision records (`docs/decisions/`) explain it; examples (`examples/`) prove it reads well. A change isn't done until all three agree.

## 1. Understand the current state

- Read `docs/decisions/README.md` and any records the change touches.
- Read the affected spec chapters and the "Open questions" list in `spec/README.md`.
- Search `examples/` for code that uses the feature.

## 2. Decide, with the user

Lay out two or three options with their costs, recommend one, and let the user choose. Weigh each against Cairn's goals (decision 0001): AI development, code that agents write reliably, a small language one person can build, and the size budget (decision 0007).

## 3. Write the decision record

Create `docs/decisions/NNNN-short-name.md` with the next number, in the same shape as the existing records: Status, Date, Context, Options (when there were real alternatives), Decision, Why, Consequences, Open. If it replaces an earlier decision, set the old record's status to "superseded by NNNN" and change nothing else in it. Add a row to `docs/decisions/README.md`.

## 4. Update the spec

Edit the affected chapters. Keep the "Status: v0 draft" line. Remove the item from "Open questions" in `spec/README.md` if this settles it, or add new open questions it raises.

## 5. Update the examples

Change every example the decision affects. If the feature is new and important, extend an example or add a new numbered one, and list it in `spec/README.md`.

## 6. Update the roadmap if work moves

If the change moves work into or between phases, edit `docs/roadmap.html` (the phase cards and, if needed, the flow diagram). The page is also a published claude.ai artifact: republish it if the session has the Artifact tool, otherwise tell the user it needs republishing.

## 7. Commit

Use a `spec:` commit subject (CONTRIBUTING.md), for example `spec: scoped capabilities for Net and Fs`. Commit only when the user asks.
