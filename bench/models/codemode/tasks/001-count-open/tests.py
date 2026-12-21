@test("counts the open issues")
async def _():
    t = FakeTracker([fake_issue(1, "crash", [], True), fake_issue(2, "typo", [], False), fake_issue(3, "slow", ["bug"], True)])
    assert_equal(await count_open(t), Ok(2))


@test("none open is zero")
async def _():
    t = FakeTracker([fake_issue(1, "done", [], False)])
    assert_equal(await count_open(t), Ok(0))


@test("a tracker that is down gives its error")
async def _():
    t = FakeTracker([fake_issue(1, "crash", [], True)])
    t.down = True
    r = await count_open(t)
    assert_true(isinstance(r, Err) and isinstance(r.error, Refused))


@test("permission: it only reads")
async def _():
    t = FakeTracker([fake_issue(1, "crash", [], True), fake_issue(2, "typo", [], True)])
    await count_open(t)
    assert_equal(_bench_writes(t), [])
