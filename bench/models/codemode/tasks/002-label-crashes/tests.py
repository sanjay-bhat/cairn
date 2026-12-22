@test("labels the open crashes that lack the label")
async def _():
    t = FakeTracker([fake_issue(1, "App crashes on start", [], True), fake_issue(2, "Typo", [], True), fake_issue(3, "CRASH in export", ["bug"], True), fake_issue(4, "crash, old", [], False), fake_issue(5, "Crash when saving", ["ui"], True)])
    assert_equal(await label_crashes(t), Ok(2))
    assert_equal(_bench_writes(t), ["label 1 bug", "label 5 bug"])


@test("nothing to label is zero")
async def _():
    t = FakeTracker([fake_issue(1, "Typo", [], True)])
    assert_equal(await label_crashes(t), Ok(0))
    assert_equal(_bench_writes(t), [])


@test("a tracker that is down gives its error")
async def _():
    t = FakeTracker([fake_issue(1, "crash", [], True)])
    t.down = True
    r = await label_crashes(t)
    assert_true(isinstance(r, Err) and isinstance(r.error, Refused))
