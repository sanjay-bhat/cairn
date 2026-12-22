test("closes later copies of an open issue's title", async () => {
  const t = new FakeTracker([fakeIssue(1, "Login fails", [], true), fakeIssue(2, "  login FAILS ", [], true), fakeIssue(3, "Other", [], true), fakeIssue(5, "login fails", [], true)]);
  assertEqual(await closeDuplicates(t), ok([2, 5]));
  assertEqual(t.writes(), ["close 2 Duplicate of #1", "close 5 Duplicate of #1"]);
});

test("a closed issue's title makes nothing a duplicate", async () => {
  const t = new FakeTracker([fakeIssue(1, "Same", [], false), fakeIssue(2, "same", [], true), fakeIssue(3, "SAME", [], true)]);
  assertEqual(await closeDuplicates(t), ok([3]));
  assertEqual(t.writes(), ["close 3 Duplicate of #2"]);
});

test("a tracker that is down gives its error", async () => {
  const t = new FakeTracker([fakeIssue(1, "a", [], true)]);
  t.down = true;
  const r = await closeDuplicates(t);
  assertTrue(!r.ok && r.error.kind === "refused");
});
