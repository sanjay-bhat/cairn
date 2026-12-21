@test("totals in the ids' order, the missing left out")
async def _():
    o = FakeOrders([fake_order(1, "Ada", [Line("NB", 2, 1250)], "paid"), fake_order(2, "Bob", [Line("KB", 1, 4900), Line("MS", 3, 500)], "shipped"), fake_order(3, "Cy", [Line("NB", 1, 1250)], "refunded"), fake_order(4, "Ada", [Line("CB", 4, 300)], "paid"), fake_order(5, "Dee", [Line("MS", 0, 500)], "paid")])
    assert_equal(await totals(o, [4, 9, 2, 5]), Ok([Total(4, 1200), Total(2, 6400), Total(5, 0)]))


@test("no ids")
async def _():
    assert_equal(await totals(FakeOrders([]), []), Ok([]))


@test("another error stops it")
async def _():
    o = FakeOrders([])
    o.down = True
    r = await totals(o, [1])
    assert_true(isinstance(r, Err) and isinstance(r.error, Declined))
