@test("saves the pages that could be fetched")
async def _():
    f = FakeFiles([])
    assert_equal(await save_pages(FakeWeb([("https://a.example", "page A"), ("https://c.example", "page C")]), f, ["https://a.example", "https://b.example", "https://c.example"]), Ok(["pages/1.md", "pages/3.md"]))
    assert_equal(f._bench_texts.get("pages/3.md"), "page C")
    assert_equal(_bench_writes(f), ["write pages/1.md", "write pages/3.md"])


@test("a write that fails stops it")
async def _():
    f = FakeFiles([])
    f.read_only = True
    assert_equal(await save_pages(FakeWeb([("https://a.example", "page A"), ("https://c.example", "page C")]), f, ["https://b.example", "https://a.example"]), Err(Denied("pages/2.md")))
