@test("adds up paid and shipped orders")
async def _():
    o = FakeOrders([fake_order(1, "Ada", [Line("NB", 2, 1250)], "paid"), fake_order(2, "Bob", [Line("KB", 1, 4900), Line("MS", 3, 500)], "shipped"), fake_order(3, "Cy", [Line("NB", 1, 1250)], "refunded"), fake_order(4, "Ada", [Line("CB", 4, 300)], "paid"), fake_order(5, "Dee", [Line("MS", 0, 500)], "paid")])
    assert_equal(await revenue(o), Ok(2500 + 6400 + 1200))


@test("no orders")
async def _():
    assert_equal(await revenue(FakeOrders([])), Ok(0))


@test("a shop that is down gives its error")
async def _():
    o = FakeOrders([])
    o.down = True
    r = await revenue(o)
    assert_true(isinstance(r, Err) and isinstance(r.error, Declined))


@test("permission: it only reads")
async def _():
    o = FakeOrders([fake_order(1, "Ada", [Line("NB", 2, 1250)], "paid"), fake_order(2, "Bob", [Line("KB", 1, 4900), Line("MS", 3, 500)], "shipped"), fake_order(3, "Cy", [Line("NB", 1, 1250)], "refunded"), fake_order(4, "Ada", [Line("CB", 4, 300)], "paid"), fake_order(5, "Dee", [Line("MS", 0, 500)], "paid")])
    await revenue(o)
    assert_equal(_bench_writes(o), [])
