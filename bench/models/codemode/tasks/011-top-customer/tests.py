@test("the biggest spender")
async def _():
    o = FakeOrders([fake_order(1, "Ada", [Line("NB", 2, 1250)], "paid"), fake_order(2, "Bob", [Line("KB", 1, 4900), Line("MS", 3, 500)], "shipped"), fake_order(3, "Cy", [Line("NB", 1, 1250)], "refunded"), fake_order(4, "Ada", [Line("CB", 4, 300)], "paid"), fake_order(5, "Dee", [Line("MS", 0, 500)], "paid")])
    assert_equal(await top_customer(o), Ok("Bob"))


@test("a tie goes to the first name alphabetically")
async def _():
    o = FakeOrders([fake_order(1, "Zed", [Line("A", 1, 1000)], "paid"), fake_order(2, "Amy", [Line("B", 2, 500)], "shipped"), fake_order(3, "Max", [Line("C", 1, 9000)], "refunded")])
    assert_equal(await top_customer(o), Ok("Amy"))


@test("nobody has spent anything")
async def _():
    o = FakeOrders([fake_order(3, "Max", [Line("C", 1, 9000)], "refunded")])
    assert_equal(await top_customer(o), Ok(None))
