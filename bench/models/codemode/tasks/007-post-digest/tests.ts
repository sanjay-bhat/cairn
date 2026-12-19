test("posts the open issues in one message", async () => {
  const t = new FakeTracker([fakeIssue(1, "Crash on start", [], true), fakeIssue(2, "Old", [], false), fakeIssue(4, "Typo", ["docs"], true)]);
  const c = new FakeChat();
  assertEqual(await postDigest(t, c), ok(true));
  assertEqual(c.posts, ["Open: #1 Crash on start; #4 Typo"]);
});

test("none open", async () => {
  const t = new FakeTracker([fakeIssue(2, "Old", [], false)]);
  const c = new FakeChat();
  await postDigest(t, c);
  assertEqual(c.posts, ["No open issues."]);
});

test("a tracker that is down posts nothing", async () => {
  const t = new FakeTracker([]);
  t.down = true;
  const c = new FakeChat();
  const r = await postDigest(t, c);
  assertTrue(!r.ok && r.error.kind === "refused");
  assertEqual(c.posts, []);
});

test("permission: it only reads the tracker", async () => {
  const t = new FakeTracker([fakeIssue(1, "Crash on start", [], true)]);
  await postDigest(t, new FakeChat());
  assertEqual(t.writes(), []);
});
