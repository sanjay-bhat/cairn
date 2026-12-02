// The Cairn extension for VS Code (and the editors built on it: Cursor, Windsurf,
// VSCodium). It does two things: says which files are Cairn and how to colour them
// (package.json), and starts `cairn lsp`, the language server, which does the rest.

const vscode = require("vscode");
const { LanguageClient, RevealOutputChannelOn } = require("vscode-languageclient/node");

/** @type {LanguageClient | undefined} */
let client;

function startClient() {
  const command = vscode.workspace.getConfiguration("cairn").get("server.path") || "cairn";
  client = new LanguageClient(
    "cairn",
    "Cairn",
    { command, args: ["lsp"] },
    {
      documentSelector: [{ language: "cairn" }],
      revealOutputChannelOn: RevealOutputChannelOn.Never,
    },
  );
  const starting = client;
  return starting.start().catch((error) => {
    // Nothing of a client that never started is left behind (its output channel, say).
    if (client === starting) client = undefined;
    starting.dispose().catch(() => {});
    // The usual reason: `cairn` isn't installed, or isn't where the setting says.
    vscode.window
      .showErrorMessage(
        `Cairn couldn't start its language server (\`${command} lsp\`): ${error.message ?? error}. Highlighting still works; errors, hover and the rest need the \`cairn\` command.`,
        "How to install",
        "Open the setting",
      )
      .then((choice) => {
        if (choice === "How to install") vscode.env.openExternal(vscode.Uri.parse("https://cairnlang.ing/#try"));
        if (choice === "Open the setting") vscode.commands.executeCommand("workbench.action.openSettings", "cairn.server.path");
      });
  });
}

async function stopClient() {
  const old = client;
  client = undefined;
  if (old) await old.stop().catch(() => {});
}

/** @param {vscode.ExtensionContext} context */
async function activate(context) {
  context.subscriptions.push(
    vscode.commands.registerCommand("cairn.restartServer", async () => {
      await stopClient();
      await startClient();
    }),
    vscode.workspace.onDidChangeConfiguration(async (event) => {
      if (event.affectsConfiguration("cairn.server.path")) {
        await stopClient();
        await startClient();
      }
    }),
  );
  await startClient();
}

function deactivate() {
  return stopClient();
}

module.exports = { activate, deactivate };
