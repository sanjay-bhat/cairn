@test("counts each kind")
async def _():
    t = FakeTracker([fake_issue(1, "a", ["bug"], True), fake_issue(2, "b", ["feature", "bug"], True), fake_issue(3, "c", ["feature"], True), fake_issue(4, "d", [], True), fake_issue(5, "e", ["bug"], False)])
    assert_equal(await kind_report(t), Ok("4 open: 2 bug, 1 feature, 1 other"))


@test("nothing open")
async def _():
    t = FakeTracker([])
    assert_equal(await kind_report(t), Ok("0 open: 0 bug, 0 feature, 0 other"))


@test("a tracker that is down gives its error")
async def _():
    t = FakeTracker([])
    t.down = True
    r = await kind_report(t)
    assert_true(isinstance(r, Err) and isinstance(r.error, Refused))


@test("permission: it only reads")
async def _():
    t = FakeTracker([fake_issue(1, "a", [], True), fake_issue(2, "b", ["bug"], True)])
    await kind_report(t)
    assert_equal(_bench_writes(t), [])
