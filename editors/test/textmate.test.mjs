// Tests the TextMate grammar (textmate/cairn.tmLanguage.json) with the engine VS Code
// uses: `node test/textmate.test.mjs`.
//
// A sample is checked token by token for the scopes that matter, and every program in the
// repository that compiles is tokenised to make sure nothing in it is marked as an error.

import { readFileSync, readdirSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import oniguruma from "vscode-oniguruma";
import textmate from "vscode-textmate";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..", "..");
const require = createRequire(import.meta.url);

await oniguruma.loadWASM(readFileSync(require.resolve("vscode-oniguruma/release/onig.wasm")).buffer);
const registry = new textmate.Registry({
  onigLib: Promise.resolve({
    createOnigScanner: (patterns) => new oniguruma.OnigScanner(patterns),
    createOnigString: (s) => new oniguruma.OnigString(s),
  }),
  loadGrammar: async () => textmate.parseRawGrammar(readFileSync(join(here, "..", "textmate", "cairn.tmLanguage.json"), "utf8"), "cairn.tmLanguage.json"),
});
const grammar = await registry.loadGrammar("source.cairn");

/** Every token of `source` as [text, innermost scope, all scopes]. */
function tokens(source) {
  const out = [];
  let state = textmate.INITIAL;
  for (const line of source.split("\n")) {
    const r = grammar.tokenizeLine(line, state);
    for (const t of r.tokens) {
      const text = line.slice(t.startIndex, t.endIndex);
      if (text.trim()) out.push([text, t.scopes[t.scopes.length - 1], t.scopes]);
    }
    state = r.ruleStack;
  }
  return out;
}

/** The scope the grammar gives the first token that is exactly `text`. */
function scopeOf(source, text, nth = 0) {
  const found = tokens(source).filter((t) => t[0] === text)[nth];
  assert.ok(found, `no token \`${text}\` (${nth}) in: ${source}`);
  return found[1];
}

const SAMPLE = `/// A place on the grid, with \`Row\` and \`Col\`.
public record Cell(int Row, int Col) {
    public int Distance() => Row + Col; // from the corner
    private int Corner() => 0;
}

enum Shape { Circle(double Radius), Empty }

[Tool("lookup")]
async int? Find<T>(List<T> xs, T x) uses Net where T : Comparable<T> {
    var total = 0x1F + 1_000 + 2.5f + 1e-9 + 42L;
    foreach (i in 0..xs.Count) {
        if (xs[i] is Some(v) && v != x) { total += 1; }
    }
    let label = $"Total {total:F2} of {xs.Count} {{braces}}\\n";
    /* a block
       comment */
    return match total { 0 => None, _ => Some(total) };
}
let raw = """
    not "closed" here
    """;
test "finds things" { Assert.Equal(Find([1], 1), None); }
`;

let passed = 0;
function test(name, body) {
  try {
    body();
    passed++;
  } catch (error) {
    console.error(`FAILED: ${name}\n${error.stack ?? error}`);
    process.exitCode = 1;
  }
}

test("words are what they are", () => {
  const is = (text, scope, nth) => assert.equal(scopeOf(SAMPLE, text, nth), scope, text);
  is("record", "storage.type.cairn");
  is("Cell", "entity.name.type.cairn");
  is("public", "storage.modifier.cairn");
  is("private", "storage.modifier.cairn");
  is("int", "support.type.primitive.cairn");
  is("Distance", "entity.name.function.cairn");
  is("async", "storage.modifier.cairn");
  is("foreach", "keyword.control.cairn");
  is("in", "keyword.control.cairn");
  is("is", "keyword.other.cairn");
  is("uses", "keyword.other.cairn");
  is("where", "keyword.other.cairn");
  is("match", "keyword.control.cairn");
  is("None", "constant.language.cairn");
  is("Some", "support.function.cairn");
  is("Tool", "entity.name.function.attribute.cairn");
  is("total", "variable.other.definition.cairn");
  is("Find", "entity.name.function.cairn");
  is("Count", "variable.other.member.cairn");
  is("Equal", "entity.name.function.member.cairn");
  is("Assert", "support.class.cairn");
  is("test", "storage.type.cairn");
  is("=>", "keyword.operator.arrow.cairn");
  is("..", "keyword.operator.range.cairn");
});

test("numbers of every kind", () => {
  for (const [text, scope] of [["0x1F", "hex"], ["1_000", "integer"], ["2.5f", "float"], ["1e-9", "float"], ["42L", "integer"], ["0", "integer"]]) {
    assert.equal(scopeOf(SAMPLE, text), `constant.numeric.${scope}.cairn`, text);
  }
  assert.equal(scopeOf("let x = 0b1010;", "0b1010"), "constant.numeric.binary.cairn");
  // A range between two numbers is two numbers, not a float.
  assert.deepEqual(tokens("0..10").map((t) => t[1]), ["constant.numeric.integer.cairn", "keyword.operator.range.cairn", "constant.numeric.integer.cairn"]);
});

test("comments and strings hold their text", () => {
  const all = tokens(SAMPLE);
  const inside = (text) => all.find((t) => t[0].includes(text))[2];
  assert.ok(inside("A place on the grid").includes("comment.line.documentation.cairn"));
  assert.ok(inside("from the corner").includes("comment.line.double-slash.cairn"));
  assert.ok(inside("a block").includes("comment.block.cairn"));
  assert.ok(inside("   comment").includes("comment.block.cairn"));
  assert.ok(inside("not \"closed\" here").includes("string.quoted.triple.cairn"));
  assert.ok(inside("finds things").includes("string.quoted.double.cairn"));
  assert.equal(scopeOf(SAMPLE, "`Row`"), "markup.inline.raw.cairn");
  // Code after a string or a comment is code again.
  assert.equal(scopeOf(SAMPLE, "return"), "keyword.control.cairn");
  assert.equal(scopeOf(SAMPLE, "Assert"), "support.class.cairn");
});

test("the holes of a string are code, and the rest is text", () => {
  const all = tokens(SAMPLE);
  const label = all.filter((t) => t[2].includes("string.quoted.double.interpolated.cairn"));
  const scope = (text) => label.find((t) => t[0] === text)?.[1];
  assert.equal(scope("total"), "variable.other.cairn");
  assert.equal(scope(":F2"), "constant.other.format.cairn");
  assert.equal(scope("Count"), "variable.other.member.cairn");
  assert.equal(scope("{{"), "constant.character.escape.cairn");
  assert.equal(scope("\\n"), "constant.character.escape.cairn");
  assert.ok(label.find((t) => t[0].includes("braces"))[1].startsWith("string."));
  // A string inside a hole, and a hole inside that.
  const nested = tokens('let s = $"a {F($"b {c}")} d";');
  assert.equal(nested.find((t) => t[0] === "c")[1], "variable.other.cairn");
  assert.ok(nested.find((t) => t[0].trim() === "d")[1].startsWith("string."));
  assert.equal(nested[nested.length - 1][0], ";");
  // A string that isn't closed ends with its line.
  assert.equal(scopeOf('let s = "open\nlet t = 1;', "let", 1), "storage.type.cairn");
});

test("words the language has set aside are marked", () => {
  assert.equal(scopeOf("let x = new Thing();", "new"), "invalid.illegal.reserved.cairn");
  assert.equal(scopeOf("return null;", "null"), "invalid.illegal.reserved.cairn");
  assert.equal(scopeOf('let s = "\\q";', "\\q"), "invalid.illegal.escape.cairn");
});

test("what the first review found stays fixed", () => {
  // An index or a list is not an attribute; every attribute in a bracket is one.
  assert.equal(scopeOf("let a = xs[Count];", "Count"), "entity.name.type.cairn");
  assert.equal(scopeOf("let a = [Some(1), None];", "Some"), "support.function.cairn");
  const attrs = tokens('[Tool, Replay("x")]\ntest "t" { }').filter((t) => t[1] === "entity.name.function.attribute.cairn").map((t) => t[0]);
  assert.deepEqual(attrs, ["Tool", "Replay"]);
  assert.equal(scopeOf("record R([Range(1, 5)] int Stars);", "Range"), "entity.name.function.attribute.cairn");
  // Four slashes is a comment; three is documentation.
  assert.equal(tokens("//// not docs")[0][1], "comment.line.double-slash.cairn");
  assert.equal(tokens("/// docs")[0][1], "comment.line.documentation.cairn");
  // A hole holds any expression: a label's colon isn't a format, and braces nest.
  const labelled = tokens('let s = $"a {F(name: 1)} b";');
  assert.ok(!labelled.some((t) => t[1] === "constant.other.format.cairn"), "a label isn't a format");
  assert.ok(labelled.find((t) => t[0].trim() === "b")[1].startsWith("string."));
  const nested = tokens('let s = $"{xs.Select(x => { x })} tail";');
  assert.ok(nested.find((t) => t[0].includes("tail"))[1].startsWith("string."), "the hole ends at its own brace");
  assert.equal(nested[nested.length - 1][0], ";");
  // An unclosed hole ends with its line, as its string does.
  assert.equal(scopeOf('let s = $"open {x\nlet t = 1;', "let", 1), "storage.type.cairn");
  // Names in any alphabet, and calls that start with a small letter.
  assert.equal(scopeOf("let café = 名前;", "名前"), "variable.other.cairn");
  assert.equal(scopeOf("tidy(1);", "tidy"), "entity.name.function.cairn");
  // `todo()` is the language's own, like `panic`.
  assert.equal(scopeOf("let n: int = todo();", "todo"), "support.function.cairn");
});

function programs(dir, out = []) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) programs(path, out);
    else if (name.endsWith(".crn")) out.push(path);
  }
  return out;
}

test("nothing in a program that compiles is marked as an error", () => {
  const files = [...programs(join(root, "examples")), ...programs(join(root, "tests", "corpus", "run")), ...programs(join(root, "bench")), ...programs(join(root, "site"))];
  assert.ok(files.length > 70, `only ${files.length} programs`);
  const keywords = new Set("async await break class continue else enum eval extend extern false for foreach if in interface is let match private public record return static test this true uses using var when where while with".split(" "));
  for (const file of files) {
    for (const [text, scope, scopes] of tokens(readFileSync(file, "utf8"))) {
      assert.ok(!scopes.some((s) => s.startsWith("invalid.")), `${file}: \`${text}\` is marked ${scope}`);
      // A keyword outside strings and comments is never a plain name.
      const code = !scopes.some((s) => s.startsWith("string.") || s.startsWith("comment.")) || scopes.includes("meta.interpolation.cairn");
      if (code && keywords.has(text)) {
        assert.ok(!scope.startsWith("variable.other") && !scope.startsWith("entity.name"), `${file}: keyword \`${text}\` is ${scope}`);
      }
    }
  }
});

console.log(`textmate: ${passed} tests passed${process.exitCode ? ", some failed" : ""}.`);
