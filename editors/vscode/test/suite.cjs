// What's checked inside VS Code: the milestone's own words are "shows highlighting,
// errors with fixes and hover types". This opens a Cairn file and asks VS Code, through
// its own commands, for what a person would see.

const assert = require("node:assert/strict");
const path = require("node:path");
const vscode = require("vscode");

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** Waits until `check()` gives something, or fails after `seconds`. */
async function until(what, check, seconds = 30) {
  const deadline = Date.now() + seconds * 1000;
  for (;;) {
    const got = await check();
    if (got) return got;
    if (Date.now() > deadline) throw new Error(`timed out waiting for ${what}`);
    await sleep(150);
  }
}

exports.run = async function run() {
  // The test's own compiler, not whatever `cairn` is on the PATH.
  await vscode.workspace.getConfiguration("cairn").update("server.path", process.env.CAIRN_TEST_SERVER, vscode.ConfigurationTarget.Global);

  const uri = vscode.Uri.file(path.join(process.env.CAIRN_TEST_FOLDER, "main.crn"));
  const document = await vscode.workspace.openTextDocument(uri);
  const editor = await vscode.window.showTextDocument(document);
  assert.equal(document.languageId, "cairn", "a .crn file is a Cairn file");
  const at = (needle, into = 0) => document.positionAt(document.getText().indexOf(needle) + into);

  // A word is a whole name, in any alphabet: what double-click selects and rename replaces.
  const word = (needle) => document.getText(document.getWordRangeAtPosition(at(needle, 1)));
  assert.equal(word("Double(int"), "Double");
  assert.equal(word("total=Double"), "total");

  // An error, where the compiler puts it.
  const diagnostics = await until("the error", () => {
    const d = vscode.languages.getDiagnostics(uri);
    return d.length ? d : null;
  });
  assert.equal(diagnostics.length, 1);
  assert.equal(diagnostics[0].code, "C0113");
  assert.equal(diagnostics[0].source, "cairn");
  assert.equal(diagnostics[0].severity, vscode.DiagnosticSeverity.Error);
  assert.equal(document.getText(diagnostics[0].range), "null");

  // Hover: a declaration with its doc comment, and a local's type.
  const hoverText = async (position) => {
    const hovers = await vscode.commands.executeCommand("vscode.executeHoverProvider", uri, position);
    return hovers.flatMap((h) => h.contents.map((c) => (typeof c === "string" ? c : c.value))).join("\n");
  };
  const onFunction = await hoverText(at("Double(cell", 2));
  assert.ok(onFunction.includes("int Double(int n)") && onFunction.includes("Twice the number."), onFunction);
  assert.ok((await hoverText(at("cell.Row", 1))).includes("let cell: Cell"));

  // The fix, offered as a quick fix and applied. Asked for until it comes: VS Code's own
  // actions (Fix, Explain, Modify) can answer before the language server has, and asking
  // once made this test fail now and then on the same code (release run of 6 December 2026).
  let actions = [];
  const fix = await until("the server's fix", async () => {
    actions = await vscode.commands.executeCommand("vscode.executeCodeActionProvider", uri, diagnostics[0].range);
    return actions.find((a) => a.title === "Use `None`");
  }).catch(() => null);
  assert.ok(fix, `no fix among: ${actions.map((a) => a.title).join(", ")}`);
  assert.equal(fix.kind.value, "quickfix");
  assert.ok(await vscode.workspace.applyEdit(fix.edit));
  await until("the error to go", () => vscode.languages.getDiagnostics(uri).length === 0);
  assert.ok(document.getText().includes("return None;"));

  // Go to definition, references, the outline, completion.
  const [definition] = await vscode.commands.executeCommand("vscode.executeDefinitionProvider", uri, at("Double(cell", 2));
  assert.equal((definition.range ?? definition.targetRange).start.line, 3);
  const references = await vscode.commands.executeCommand("vscode.executeReferenceProvider", uri, at("cell =", 1));
  assert.equal(references.length, 2);
  const symbols = await vscode.commands.executeCommand("vscode.executeDocumentSymbolProvider", uri);
  assert.deepEqual(symbols.map((s) => s.name), ["Cell", "Double", "Find", "cell", "total"]);
  assert.equal(symbols[0].children.length, 2);
  const completion = await vscode.commands.executeCommand("vscode.executeCompletionItemProvider", uri, at("cell.Row", 5));
  const labels = completion.items.map((i) => (typeof i.label === "string" ? i.label : i.label.label));
  assert.ok(labels.includes("Row") && labels.includes("Col"), labels.join(", "));

  // Rename, and formatting.
  const rename = await vscode.commands.executeCommand("vscode.executeDocumentRenameProvider", uri, at("Row);", 1), "Line");
  assert.ok(await vscode.workspace.applyEdit(rename));
  assert.ok(document.getText().includes("record Cell(int Line, int Col);") && document.getText().includes("cell.Line"));
  const edits = await vscode.commands.executeCommand("vscode.executeFormatDocumentProvider", uri, { tabSize: 4, insertSpaces: true });
  assert.ok(edits?.length, "the formatter had something to change");
  const formatting = new vscode.WorkspaceEdit();
  formatting.set(uri, edits);
  assert.ok(await vscode.workspace.applyEdit(formatting));
  assert.ok(document.getText().includes("let total = Double(cell.Line);"), document.getText());

  // A rename the server refuses (`Main` is where a program starts) changes nothing:
  // VS Code keeps the server's reason for its own pop-up.
  const before = document.getText();
  const refused = await Promise.resolve(vscode.commands.executeCommand("vscode.executeDocumentRenameProvider", uri, at("Double(int", 1), "Main")).catch(() => undefined);
  assert.ok(!refused || refused.size === 0, "a refused rename has no edits");
  assert.equal(document.getText(), before);

  // The restart command leaves a working server.
  await vscode.commands.executeCommand("cairn.restartServer");
  const again = await hoverText(at("Double(cell", 2));
  assert.ok(again.includes("int Double(int n)"), "the server answers after a restart");
  await editor.document.save();
};
