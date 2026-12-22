@test("writes the index of the other Markdown files")
async def _():
    f = FakeFiles([("docs/a.md", "one two three"), ("docs/index.md", "old index"), ("docs/notes.txt", "skip me"), ("docs/z/b.md", "four\nfive")])
    assert_equal(await write_index(f, "docs"), Ok(2))
    assert_equal(f._bench_texts.get("docs/index.md"), "- docs/a.md (3 words)\n- docs/z/b.md (2 words)")
    assert_equal(_bench_writes(f), ["write docs/index.md"])


@test("a folder whose files can't be written")
async def _():
    f = FakeFiles([("docs/a.md", "one two three"), ("docs/index.md", "old index"), ("docs/notes.txt", "skip me"), ("docs/z/b.md", "four\nfive")])
    f.read_only = True
    assert_equal(await write_index(f, "docs"), Err(Denied("docs/index.md")))
