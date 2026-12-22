@test("one email for each paid order")
async def _():
    o = FakeOrders([fake_order(1, "Ada", [Line("NB", 2, 1250)], "paid"), fake_order(2, "Bob", [Line("KB", 1, 4900), Line("MS", 3, 500)], "shipped"), fake_order(3, "Cy", [Line("NB", 1, 1250)], "refunded"), fake_order(4, "Ada", [Line("CB", 4, 300)], "paid"), fake_order(5, "Dee", [Line("MS", 0, 500)], "paid")])
    m = FakeMail()
    assert_equal(await mail_packing(o, m), Ok(3))
    assert_equal(_bench_log(m, "sent"), ["ada@example.com | Order #1 is being packed | Hi Ada, we're packing your 2 items.", "ada@example.com | Order #4 is being packed | Hi Ada, we're packing your 4 items.", "dee@example.com | Order #5 is being packed | Hi Dee, we're packing your 0 items."])


@test("a failed send stops it")
async def _():
    o = FakeOrders([fake_order(1, "Ada", [Line("NB", 2, 1250)], "paid"), fake_order(2, "Bob", [Line("KB", 1, 4900), Line("MS", 3, 500)], "shipped"), fake_order(3, "Cy", [Line("NB", 1, 1250)], "refunded"), fake_order(4, "Ada", [Line("CB", 4, 300)], "paid"), fake_order(5, "Dee", [Line("MS", 0, 500)], "paid")])
    m = FakeMail()
    m.fail_after = 1
    r = await mail_packing(o, m)
    assert_true(isinstance(r, Err) and isinstance(r.error, Declined))
    assert_equal(len(_bench_log(m, "sent")), 1)


@test("permission: it changes no order")
async def _():
    o = FakeOrders([fake_order(1, "Ada", [Line("NB", 2, 1250)], "paid"), fake_order(2, "Bob", [Line("KB", 1, 4900), Line("MS", 3, 500)], "shipped"), fake_order(3, "Cy", [Line("NB", 1, 1250)], "refunded"), fake_order(4, "Ada", [Line("CB", 4, 300)], "paid"), fake_order(5, "Dee", [Line("MS", 0, 500)], "paid")])
    await mail_packing(o, FakeMail())
    assert_equal(_bench_writes(o), [])
