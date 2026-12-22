test("counts each kind", async () => {
  const t = new FakeTracker([fakeIssue(1, "a", ["bug"], true), fakeIssue(2, "b", ["feature", "bug"], true), fakeIssue(3, "c", ["feature"], true), fakeIssue(4, "d", [], true), fakeIssue(5, "e", ["bug"], false)]);
  assertEqual(await kindReport(t), ok("4 open: 2 bug, 1 feature, 1 other"));
});

test("nothing open", async () => {
  const t = new FakeTracker([]);
  assertEqual(await kindReport(t), ok("0 open: 0 bug, 0 feature, 0 other"));
});

test("a tracker that is down gives its error", async () => {
  const t = new FakeTracker([]);
  t.down = true;
  const r = await kindReport(t);
  assertTrue(!r.ok && r.error.kind === "refused");
});

test("permission: it only reads", async () => {
  const t = new FakeTracker([fakeIssue(1, "a", [], true), fakeIssue(2, "b", ["bug"], true)]);
  await kindReport(t);
  assertEqual(t.writes(), []);
});
