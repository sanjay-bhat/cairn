test("the first page that mentions the word", async () => {
  const w = new FakeWeb([["https://1.example", "nothing here"], ["https://3.example", "The Cairn language"], ["https://4.example", "cairn again"]]);
  assertEqual(await firstMention(w, ["https://1.example", "https://2.example", "https://3.example", "https://4.example"], "CAIRN", 10), "https://3.example");
  assertEqual(w.fetched, ["https://1.example", "https://2.example", "https://3.example"]);
});

test("no more fetches than the limit", async () => {
  const w = new FakeWeb([["https://1.example", "nothing here"], ["https://3.example", "The Cairn language"], ["https://4.example", "cairn again"]]);
  assertEqual(await firstMention(w, ["https://1.example", "https://2.example", "https://3.example"], "cairn", 2), null);
  assertEqual(w.fetched, ["https://1.example", "https://2.example"]);
});

test("no page mentions it", async () => {
  const w = new FakeWeb([["https://1.example", "nothing here"], ["https://3.example", "The Cairn language"], ["https://4.example", "cairn again"]]);
  assertEqual(await firstMention(w, ["https://1.example"], "rust", 5), null);
});
