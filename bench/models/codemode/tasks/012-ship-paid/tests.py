@test("ships the paid orders with every quantity above zero")
async def _():
    o = FakeOrders([fake_order(1, "Ada", [Line("NB", 2, 1250)], "paid"), fake_order(2, "Bob", [Line("KB", 1, 4900), Line("MS", 3, 500)], "shipped"), fake_order(3, "Cy", [Line("NB", 1, 1250)], "refunded"), fake_order(4, "Ada", [Line("CB", 4, 300)], "paid"), fake_order(5, "Dee", [Line("MS", 0, 500)], "paid")])
    assert_equal(await ship_paid(o), Ok([1, 4]))
    assert_equal(_bench_writes(o), ["status 1 shipped", "status 4 shipped"])


@test("nothing paid")
async def _():
    o = FakeOrders([])
    assert_equal(await ship_paid(o), Ok([]))
    assert_equal(_bench_writes(o), [])


@test("a shop that is down gives its error")
async def _():
    o = FakeOrders([])
    o.down = True
    r = await ship_paid(o)
    assert_true(isinstance(r, Err) and isinstance(r.error, Declined))
