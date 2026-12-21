@test("each page's title, in order")
async def _():
    w = FakeWeb([("https://a.example", "intro\n# Getting started\n# Second"), ("https://b.example", "no title here"), ("https://c.example", "# Hello")])
    assert_equal(await page_titles(w, ["https://c.example", "https://a.example", "https://gone.example", "https://b.example"]), ["Hello", "Getting started", "(unreachable)", "(untitled)"])


@test("no urls")
async def _():
    w = FakeWeb([("https://a.example", "intro\n# Getting started\n# Second"), ("https://b.example", "no title here"), ("https://c.example", "# Hello")])
    assert_equal(await page_titles(w, []), [])
    assert_equal(_bench_log(w, "fetched"), [])
