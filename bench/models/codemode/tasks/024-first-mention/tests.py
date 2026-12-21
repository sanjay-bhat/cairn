@test("the first page that mentions the word")
async def _():
    w = FakeWeb([("https://1.example", "nothing here"), ("https://3.example", "The Cairn language"), ("https://4.example", "cairn again")])
    assert_equal(await first_mention(w, ["https://1.example", "https://2.example", "https://3.example", "https://4.example"], "CAIRN", 10), "https://3.example")
    assert_equal(_bench_log(w, "fetched"), ["https://1.example", "https://2.example", "https://3.example"])


@test("no more fetches than the limit")
async def _():
    w = FakeWeb([("https://1.example", "nothing here"), ("https://3.example", "The Cairn language"), ("https://4.example", "cairn again")])
    assert_equal(await first_mention(w, ["https://1.example", "https://2.example", "https://3.example"], "cairn", 2), None)
    assert_equal(_bench_log(w, "fetched"), ["https://1.example", "https://2.example"])


@test("no page mentions it")
async def _():
    w = FakeWeb([("https://1.example", "nothing here"), ("https://3.example", "The Cairn language"), ("https://4.example", "cairn again")])
    assert_equal(await first_mention(w, ["https://1.example"], "rust", 5), None)
