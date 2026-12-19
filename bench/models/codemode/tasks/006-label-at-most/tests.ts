test("labels the smallest ids, no more than the limit", async () => {
  const t = new FakeTracker([fakeIssue(1, "a", [], true), fakeIssue(2, "b", ["seen"], true), fakeIssue(3, "c", [], false), fakeIssue(4, "d", [], true), fakeIssue(6, "e", [], true), fakeIssue(7, "f", [], true)]);
  assertEqual(await labelAtMost(t, "seen", 3), ok(3));
  assertEqual(t.writes(), ["label 1 seen", "label 4 seen", "label 6 seen"]);
});

test("fewer to label than the limit", async () => {
  const t = new FakeTracker([fakeIssue(1, "a", [], true), fakeIssue(2, "b", ["seen"], true)]);
  assertEqual(await labelAtMost(t, "seen", 5), ok(1));
  assertEqual(t.writes(), ["label 1 seen"]);
});

test("a limit of zero labels nothing", async () => {
  const t = new FakeTracker([fakeIssue(1, "a", [], true)]);
  assertEqual(await labelAtMost(t, "seen", 0), ok(0));
  assertEqual(t.writes(), []);
});
