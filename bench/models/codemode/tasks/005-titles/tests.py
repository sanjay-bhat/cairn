@test("titles in the ids' order, and the missing apart")
async def _():
    t = FakeTracker([fake_issue(1, "one", [], True), fake_issue(2, "two", [], False), fake_issue(3, "three", [], True)])
    assert_equal(await titles(t, [3, 9, 1, 7, 2]), Ok(Found(["three", "one", "two"], [9, 7])))


@test("no ids")
async def _():
    t = FakeTracker([fake_issue(1, "one", [], True)])
    assert_equal(await titles(t, []), Ok(Found([], [])))


@test("another error stops it")
async def _():
    t = FakeTracker([fake_issue(1, "one", [], True)])
    t.down = True
    r = await titles(t, [1, 2])
    assert_true(isinstance(r, Err) and isinstance(r.error, Refused))
