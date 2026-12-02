// Runs the extension inside a real VS Code and checks it there: `node test/run.mjs`.
//
// It uses the VS Code installed on this machine if there is one (VSCODE_PATH, or the usual
// place on a Mac); otherwise it downloads one. The window opens with its own empty profile,
// so nothing of yours is touched. CAIRN is the `cairn` to use (default: the debug build).

import { existsSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { runTests } from "@vscode/test-electron";

const here = dirname(fileURLToPath(import.meta.url));
const extension = resolve(here, "..");
const cairn = resolve(process.env.CAIRN ?? join(extension, "..", "..", "target", "debug", "cairn"));
if (!existsSync(cairn)) {
  console.error(`error: no cairn at ${cairn}: build it with \`cargo build -p cairn\`, or set CAIRN`);
  process.exit(2);
}
const installed = [process.env.VSCODE_PATH, "/Applications/Visual Studio Code.app/Contents/MacOS/Electron", "/Applications/Visual Studio Code.app/Contents/MacOS/Code"].find((p) => p && existsSync(p));

const work = mkdtempSync(join(tmpdir(), "cairn-vscode-"));
const folder = join(work, "project");
const { mkdirSync } = await import("node:fs");
mkdirSync(folder);
writeFileSync(join(folder, "main.crn"), "record Cell(int Row, int Col);\n\n/// Twice the number.\nint Double(int n) => n * 2;\n\nint? Find(List<int> xs) {\n    return null;\n}\n\nlet cell = Cell(1, 2);\nlet  total=Double(cell.Row);\nConsole.Print(total);\n");
try {
  await runTests({
    ...(installed ? { vscodeExecutablePath: installed } : {}),
    extensionDevelopmentPath: extension,
    extensionTestsPath: join(here, "suite.cjs"),
    extensionTestsEnv: { CAIRN_TEST_SERVER: cairn, CAIRN_TEST_FOLDER: folder },
    launchArgs: [folder, "--disable-extensions", "--user-data-dir", join(work, "profile"), "--extensions-dir", join(work, "extensions"), "--disable-workspace-trust", "--skip-welcome", "--skip-release-notes"],
  });
  console.log("vscode: the extension works in VS Code.");
} catch (error) {
  console.error(`vscode: FAILED: ${error?.message ?? error}`);
  process.exitCode = 1;
} finally {
  rmSync(work, { recursive: true, force: true });
}
