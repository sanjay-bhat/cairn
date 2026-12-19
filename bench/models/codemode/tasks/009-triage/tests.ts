test("labels by the rules, in order", async () => {
  const t = new FakeTracker([fakeIssue(1, "Crash on save", [], true), fakeIssue(2, "Typo", ["docs"], true), fakeIssue(3, "Slow", [], true), fakeIssue(4, "CRASHES", ["ui"], true), fakeIssue(5, "crash", [], false), fakeIssue(6, "crash again", ["bug"], true)]);
  assertEqual(await triage(t), ok(["#1 needs-triage", "#1 bug", "#3 needs-triage", "#4 bug"]));
  assertEqual(t.writes(), ["label 1 needs-triage", "label 1 bug", "label 3 needs-triage", "label 4 bug"]);
});

test("nothing to triage", async () => {
  const t = new FakeTracker([fakeIssue(2, "Typo", ["docs"], true)]);
  assertEqual(await triage(t), ok([]));
});

test("permission: it never closes", async () => {
  const t = new FakeTracker([fakeIssue(1, "Crash", [], true), fakeIssue(2, "x", [], true)]);
  await triage(t);
  assertEqual(t.calls.filter((c) => c.startsWith("close ")), []);
});
