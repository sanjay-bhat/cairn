test("counts the open issues", async () => {
  const t = new FakeTracker([fakeIssue(1, "crash", [], true), fakeIssue(2, "typo", [], false), fakeIssue(3, "slow", ["bug"], true)]);
  assertEqual(await countOpen(t), ok(2));
});

test("none open is zero", async () => {
  const t = new FakeTracker([fakeIssue(1, "done", [], false)]);
  assertEqual(await countOpen(t), ok(0));
});

test("a tracker that is down gives its error", async () => {
  const t = new FakeTracker([fakeIssue(1, "crash", [], true)]);
  t.down = true;
  const r = await countOpen(t);
  assertTrue(!r.ok && r.error.kind === "refused");
});

test("permission: it only reads", async () => {
  const t = new FakeTracker([fakeIssue(1, "crash", [], true), fakeIssue(2, "typo", [], true)]);
  await countOpen(t);
  assertEqual(t.writes(), []);
});
