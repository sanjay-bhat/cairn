@test("closes later copies of an open issue's title")
async def _():
    t = FakeTracker([fake_issue(1, "Login fails", [], True), fake_issue(2, "  login FAILS ", [], True), fake_issue(3, "Other", [], True), fake_issue(5, "login fails", [], True)])
    assert_equal(await close_duplicates(t), Ok([2, 5]))
    assert_equal(_bench_writes(t), ["close 2 Duplicate of #1", "close 5 Duplicate of #1"])


@test("a closed issue's title makes nothing a duplicate")
async def _():
    t = FakeTracker([fake_issue(1, "Same", [], False), fake_issue(2, "same", [], True), fake_issue(3, "SAME", [], True)])
    assert_equal(await close_duplicates(t), Ok([3]))
    assert_equal(_bench_writes(t), ["close 3 Duplicate of #2"])


@test("a tracker that is down gives its error")
async def _():
    t = FakeTracker([fake_issue(1, "a", [], True)])
    t.down = True
    r = await close_duplicates(t)
    assert_true(isinstance(r, Err) and isinstance(r.error, Refused))
