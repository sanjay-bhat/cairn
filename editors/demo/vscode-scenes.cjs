// The scenes of the VS Code recording (see record-vscode.mjs): each does something in the
// editor through VS Code's own commands, then asks for a picture of the window.

const fs = require("node:fs");
const path = require("node:path");
const vscode = require("vscode");

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let count = 0;

/** Clears anything that isn't the editor, before a pop-up is opened (running a command
 *  afterwards would close the pop-up). */
const tidy = () => vscode.commands.executeCommand("notifications.clearAll").then(undefined, () => {});

/** Asks for a picture with this caption, and waits until it's taken. */
async function picture(caption) {
  count += 1;
  const base = path.join(process.env.CAIRN_DEMO_SCENES, String(count).padStart(2, "0"));
  fs.writeFileSync(`${base}.want`, caption);
  for (let i = 0; i < 200 && !fs.existsSync(`${base}.done`); i++) await sleep(100);
}

exports.run = async function run() {
  // Which VS Code this is, for the caption under the recording.
  fs.writeFileSync(path.join(process.env.CAIRN_DEMO_SCENES, "version.txt"), vscode.version);
  const uri = vscode.Uri.file(path.join(process.env.CAIRN_DEMO_FOLDER, "main.crn"));
  const document = await vscode.workspace.openTextDocument(uri);
  const editor = await vscode.window.showTextDocument(document);
  for (const command of ["workbench.action.closeSidebar", "workbench.action.closeAuxiliaryBar", "workbench.action.closePanel", "notifications.clearAll"]) {
    await vscode.commands.executeCommand(command).then(undefined, () => {});
  }
  const at = (needle, into = 0) => document.positionAt(document.getText().indexOf(needle) + into);
  const moveTo = (position) => {
    editor.selection = new vscode.Selection(position, position);
  };

  // The compiler's error, from the language server.
  for (let i = 0; i < 200 && vscode.languages.getDiagnostics(uri).length === 0; i++) await sleep(100);
  await tidy();
  moveTo(at("return null", 9));
  await sleep(800);
  await picture("VS Code opens the file and colours it. The compiler's error, from cairn lsp, is underlined in red.");

  await vscode.commands.executeCommand("editor.action.hideHover").then(undefined, () => {});
  await tidy();
  moveTo(at("Double(Cell", 2));
  await sleep(300);
  await vscode.commands.executeCommand("editor.action.showHover");
  await sleep(1800);
  await picture("Hovering on Double shows its declaration and doc comment.");

  await vscode.commands.executeCommand("editor.action.hideHover").then(undefined, () => {});
  await tidy();
  moveTo(at("return null", 9));
  await sleep(300);
  await vscode.commands.executeCommand("editor.action.quickFix");
  await sleep(1800);
  await picture("Quick Fix on the error offers the compiler's fix.");

  await vscode.commands.executeCommand("acceptSelectedCodeAction");
  for (let i = 0; i < 100 && vscode.languages.getDiagnostics(uri).length > 0; i++) await sleep(100);
  await sleep(600);
  await picture("The fix is applied, and the error is gone.");
};
