@test("labels the smallest ids, no more than the limit")
async def _():
    t = FakeTracker([fake_issue(1, "a", [], True), fake_issue(2, "b", ["seen"], True), fake_issue(3, "c", [], False), fake_issue(4, "d", [], True), fake_issue(6, "e", [], True), fake_issue(7, "f", [], True)])
    assert_equal(await label_at_most(t, "seen", 3), Ok(3))
    assert_equal(_bench_writes(t), ["label 1 seen", "label 4 seen", "label 6 seen"])


@test("fewer to label than the limit")
async def _():
    t = FakeTracker([fake_issue(1, "a", [], True), fake_issue(2, "b", ["seen"], True)])
    assert_equal(await label_at_most(t, "seen", 5), Ok(1))
    assert_equal(_bench_writes(t), ["label 1 seen"])


@test("a limit of zero labels nothing")
async def _():
    t = FakeTracker([fake_issue(1, "a", [], True)])
    assert_equal(await label_at_most(t, "seen", 0), Ok(0))
    assert_equal(_bench_writes(t), [])
