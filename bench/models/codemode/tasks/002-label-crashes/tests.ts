test("labels the open crashes that lack the label", async () => {
  const t = new FakeTracker([fakeIssue(1, "App crashes on start", [], true), fakeIssue(2, "Typo", [], true), fakeIssue(3, "CRASH in export", ["bug"], true), fakeIssue(4, "crash, old", [], false), fakeIssue(5, "Crash when saving", ["ui"], true)]);
  assertEqual(await labelCrashes(t), ok(2));
  assertEqual(t.writes(), ["label 1 bug", "label 5 bug"]);
});

test("nothing to label is zero", async () => {
  const t = new FakeTracker([fakeIssue(1, "Typo", [], true)]);
  assertEqual(await labelCrashes(t), ok(0));
  assertEqual(t.writes(), []);
});

test("a tracker that is down gives its error", async () => {
  const t = new FakeTracker([fakeIssue(1, "crash", [], true)]);
  t.down = true;
  const r = await labelCrashes(t);
  assertTrue(!r.ok && r.error.kind === "refused");
});
