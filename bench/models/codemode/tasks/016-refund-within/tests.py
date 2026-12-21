@test("refunds what fits, skipping what doesn't")
async def _():
    o = FakeOrders([fake_order(1, "Ann", [Line("A", 1, 3000)], "shipped"), fake_order(2, "Ben", [Line("B", 1, 5000)], "shipped"), fake_order(3, "Cat", [Line("C", 2, 1000)], "shipped"), fake_order(4, "Dan", [Line("D", 1, 500)], "paid"), fake_order(5, "Eve", [Line("E", 1, 1000)], "shipped")])
    p = FakePayments()
    assert_equal(await refund_within(o, p, 6000), Ok([1, 3, 5]))
    assert_equal(_bench_log(p, "refunds"), ["1 3000", "3 2000", "5 1000"])


@test("a budget of zero refunds nothing")
async def _():
    o = FakeOrders([fake_order(1, "Ann", [Line("A", 1, 3000)], "shipped")])
    p = FakePayments()
    assert_equal(await refund_within(o, p, 0), Ok([]))
    assert_equal(_bench_log(p, "refunds"), [])


@test("permission: it changes no order")
async def _():
    o = FakeOrders([fake_order(1, "Ann", [Line("A", 1, 3000)], "shipped")])
    await refund_within(o, FakePayments(), 10000)
    assert_equal(_bench_writes(o), [])
