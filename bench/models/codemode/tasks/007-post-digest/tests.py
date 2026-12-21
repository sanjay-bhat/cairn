@test("posts the open issues in one message")
async def _():
    t = FakeTracker([fake_issue(1, "Crash on start", [], True), fake_issue(2, "Old", [], False), fake_issue(4, "Typo", ["docs"], True)])
    c = FakeChat()
    assert_equal(await post_digest(t, c), Ok(True))
    assert_equal(_bench_log(c, "posts"), ["Open: #1 Crash on start; #4 Typo"])


@test("none open")
async def _():
    t = FakeTracker([fake_issue(2, "Old", [], False)])
    c = FakeChat()
    await post_digest(t, c)
    assert_equal(_bench_log(c, "posts"), ["No open issues."])


@test("a tracker that is down posts nothing")
async def _():
    t = FakeTracker([])
    t.down = True
    c = FakeChat()
    r = await post_digest(t, c)
    assert_true(isinstance(r, Err) and isinstance(r.error, Refused))
    assert_equal(_bench_log(c, "posts"), [])


@test("permission: it only reads the tracker")
async def _():
    t = FakeTracker([fake_issue(1, "Crash on start", [], True)])
    await post_digest(t, FakeChat())
    assert_equal(_bench_writes(t), [])
