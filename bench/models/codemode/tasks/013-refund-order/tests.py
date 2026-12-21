@test("refunds the total, then marks it refunded")
async def _():
    o = FakeOrders([fake_order(1, "Ada", [Line("NB", 2, 1250)], "paid"), fake_order(2, "Bob", [Line("KB", 1, 4900), Line("MS", 3, 500)], "shipped"), fake_order(3, "Cy", [Line("NB", 1, 1250)], "refunded"), fake_order(4, "Ada", [Line("CB", 4, 300)], "paid"), fake_order(5, "Dee", [Line("MS", 0, 500)], "paid")])
    p = FakePayments()
    assert_equal(await refund_order(o, p, 2), Ok(6400))
    assert_equal(_bench_log(p, "refunds"), ["2 6400"])
    assert_equal(_bench_writes(o), ["status 2 refunded"])


@test("an order refunded already changes nothing")
async def _():
    o = FakeOrders([fake_order(1, "Ada", [Line("NB", 2, 1250)], "paid"), fake_order(2, "Bob", [Line("KB", 1, 4900), Line("MS", 3, 500)], "shipped"), fake_order(3, "Cy", [Line("NB", 1, 1250)], "refunded"), fake_order(4, "Ada", [Line("CB", 4, 300)], "paid"), fake_order(5, "Dee", [Line("MS", 0, 500)], "paid")])
    p = FakePayments()
    assert_equal(await refund_order(o, p, 3), Err(Declined("already refunded")))
    assert_equal(_bench_log(p, "refunds"), [])
    assert_equal(_bench_writes(o), [])


@test("a declined refund leaves the status")
async def _():
    o = FakeOrders([fake_order(1, "Ada", [Line("NB", 2, 1250)], "paid"), fake_order(2, "Bob", [Line("KB", 1, 4900), Line("MS", 3, 500)], "shipped"), fake_order(3, "Cy", [Line("NB", 1, 1250)], "refunded"), fake_order(4, "Ada", [Line("CB", 4, 300)], "paid"), fake_order(5, "Dee", [Line("MS", 0, 500)], "paid")])
    p = FakePayments()
    p.declines.append(1)
    r = await refund_order(o, p, 1)
    assert_true(isinstance(r, Err) and isinstance(r.error, Declined))
    assert_equal(_bench_writes(o), [])


@test("an order that isn't there")
async def _():
    o = FakeOrders([fake_order(1, "Ada", [Line("NB", 2, 1250)], "paid"), fake_order(2, "Bob", [Line("KB", 1, 4900), Line("MS", 3, 500)], "shipped"), fake_order(3, "Cy", [Line("NB", 1, 1250)], "refunded"), fake_order(4, "Ada", [Line("CB", 4, 300)], "paid"), fake_order(5, "Dee", [Line("MS", 0, 500)], "paid")])
    assert_equal(await refund_order(o, FakePayments(), 42), Err(NoSuchOrder(42)))
