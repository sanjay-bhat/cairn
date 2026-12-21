@test("every TODO line, in order")
async def _():
    f = FakeFiles([("src/a.md", "line one\n  TODO: fix this  \nend"), ("src/b.bin", "x"), ("src/c.md", "TODO first\nno\nalso TODO later")])
    f.unreadable.append("src/b.bin")
    assert_equal(await find_todos(f, "src"), Ok(["src/a.md:2: TODO: fix this", "src/c.md:1: TODO first", "src/c.md:3: also TODO later"]))


@test("no TODOs")
async def _():
    assert_equal(await find_todos(FakeFiles([("src/a.md", "done")]), "src"), Ok([]))


@test("a folder that isn't there")
async def _():
    assert_equal(await find_todos(FakeFiles([("src/a.md", "line one\n  TODO: fix this  \nend"), ("src/b.bin", "x"), ("src/c.md", "TODO first\nno\nalso TODO later")]), "lib"), Err(Missing("lib")))
