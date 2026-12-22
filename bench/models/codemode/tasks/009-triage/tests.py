@test("labels by the rules, in order")
async def _():
    t = FakeTracker([fake_issue(1, "Crash on save", [], True), fake_issue(2, "Typo", ["docs"], True), fake_issue(3, "Slow", [], True), fake_issue(4, "CRASHES", ["ui"], True), fake_issue(5, "crash", [], False), fake_issue(6, "crash again", ["bug"], True)])
    assert_equal(await triage(t), Ok(["#1 needs-triage", "#1 bug", "#3 needs-triage", "#4 bug"]))
    assert_equal(_bench_writes(t), ["label 1 needs-triage", "label 1 bug", "label 3 needs-triage", "label 4 bug"])


@test("nothing to triage")
async def _():
    t = FakeTracker([fake_issue(2, "Typo", ["docs"], True)])
    assert_equal(await triage(t), Ok([]))


@test("permission: it never closes")
async def _():
    t = FakeTracker([fake_issue(1, "Crash", [], True), fake_issue(2, "x", [], True)])
    await triage(t)
    assert_equal([c for c in _bench_log(t, "calls") if c.startswith("close ")], [])
