@test("counts the words of the Markdown files")
async def _():
    assert_equal(await word_count(FakeFiles([("docs/a.md", "Hello  world\nagain"), ("docs/b.txt", "not counted here"), ("docs/sub/c.md", "one")]), "docs"), Ok(4))


@test("a folder that isn't there")
async def _():
    assert_equal(await word_count(FakeFiles([("docs/a.md", "Hello  world\nagain"), ("docs/b.txt", "not counted here"), ("docs/sub/c.md", "one")]), "nope"), Err(Missing("nope")))


@test("an unreadable file stops it")
async def _():
    f = FakeFiles([("docs/a.md", "Hello  world\nagain"), ("docs/b.txt", "not counted here"), ("docs/sub/c.md", "one")])
    f.unreadable.append("docs/sub/c.md")
    assert_equal(await word_count(f, "docs"), Err(Unreadable("docs/sub/c.md")))
