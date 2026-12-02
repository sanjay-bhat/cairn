// Records VS Code showing Cairn, for the website: `node editors/demo/record-vscode.mjs`
// (after `npm install` in editors/vscode, and with ffmpeg installed).
//
// The extension is loaded into a real VS Code with a profile of its own. A script inside
// it (vscode-scenes.cjs) does what a person would: opens a file, hovers, asks for the
// quick fix, accepts it. At each point this script takes a picture of the window through
// VS Code's own debugging interface, so every frame is what VS Code drew.

import { spawnSync } from "node:child_process";
import { createRequire } from "node:module";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const extension = resolve(here, "..", "vscode");
const root = resolve(here, "..", "..");
const out = join(root, "site", "editors");
const cairn = resolve(process.env.CAIRN ?? join(root, "target", "debug", "cairn"));
const require = createRequire(join(extension, "package.json"));
const { runTests } = require("@vscode/test-electron");
const installed = [process.env.VSCODE_PATH, "/Applications/Visual Studio Code.app/Contents/MacOS/Code", "/Applications/Visual Studio Code.app/Contents/MacOS/Electron"].find((p) => p && existsSync(p));
const PORT = 9347;
const SIZE = { width: 900, height: 500 };

const work = mkdtempSync(join(tmpdir(), "cairn-vscode-demo-"));
const folder = join(work, "project");
const scenes = join(work, "scenes");
mkdirSync(folder);
mkdirSync(scenes);
writeFileSync(join(folder, "main.crn"), 'record Cell(int Row, int Col);\n\n/// Twice the number.\nint Double(int n) => n * 2;\n\nint? Find(List<int> xs) {\n    return null;\n}\n\nlet total = Double(Cell(1, 2).Row);\nConsole.Print($"sum {total}");\n');
// A plain window: the editor and nothing else.
mkdirSync(join(work, "profile", "User"), { recursive: true });
writeFileSync(join(work, "profile", "User", "settings.json"), JSON.stringify({
  "cairn.server.path": cairn,
  "workbench.colorTheme": "Default Dark Modern",
  "workbench.activityBar.location": "hidden",
  "workbench.startupEditor": "none",
  "workbench.layoutControl.enabled": false,
  "workbench.tips.enabled": false,
  "window.title": "${activeEditorShort}",
  "chat.disableAIFeatures": true,
  "extensions.ignoreRecommendations": true,
  "window.commandCenter": false,
  "editor.minimap.enabled": false,
  "editor.fontSize": 15,
  "editor.lineHeight": 24,
  "editor.stickyScroll.enabled": false,
  "editor.lightbulb.enabled": "off",
  "breadcrumbs.enabled": false,
  "chat.commandCenter.enabled": false,
  "telemetry.telemetryLevel": "off",
  "update.mode": "none",
  "security.workspace.trust.enabled": false,
}, null, 2));

/** One picture of the VS Code window, as PNG bytes. (The window is never resized for
 *  it: a change of size closes whatever pop-up is open.) */
async function picture(setup = false) {
  const targets = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
  const page = targets.find((t) => t.type === "page" && /workbench/.test(t.url)) ?? targets.find((t) => t.type === "page");
  const socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((ok, fail) => { socket.onopen = ok; socket.onerror = fail; });
  let next = 1;
  const call = (method, params = {}) => new Promise((ok) => {
    const id = next++;
    const listen = (event) => {
      const message = JSON.parse(event.data);
      if (message.id === id) { socket.removeEventListener("message", listen); ok(message.result); }
    };
    socket.addEventListener("message", listen);
    socket.send(JSON.stringify({ id, method, params }));
  });
  if (setup) {
    socket.close();
    return null;
  }
  // The top-left of the window, where the code is: the rest of a large window is empty.
  const shot = await call("Page.captureScreenshot", { format: "png", clip: { x: 0, y: 0, ...SIZE, scale: 1 } });
  socket.close();
  return Buffer.from(shot.data, "base64");
}

// The scenes ask for a picture by writing `<n>.want` with the caption; they go on when
// `<n>.done` appears.
const frames = [];
let running = true;
const watcher = (async () => {
  while (running) {
    for (const name of readdirSync(scenes).filter((n) => n.endsWith(".want")).sort()) {
      const n = name.replace(".want", "");
      if (existsSync(join(scenes, `${n}.done`))) continue;
      const caption = readFileSync(join(scenes, name), "utf8");
      if (caption === "(set the window's size)") {
        await picture(true);
      } else {
        const png = join(scenes, `${n}.png`);
        writeFileSync(png, await picture());
        frames.push({ n, caption, png });
      }
      writeFileSync(join(scenes, `${n}.done`), "");
    }
    await new Promise((r) => setTimeout(r, 150));
  }
})();

let failed = false;
try {
  await runTests({
    ...(installed ? { vscodeExecutablePath: installed } : {}),
    extensionDevelopmentPath: extension,
    extensionTestsPath: join(here, "vscode-scenes.cjs"),
    extensionTestsEnv: { CAIRN_DEMO_FOLDER: folder, CAIRN_DEMO_SCENES: scenes },
    // No other extensions are loaded: the profile and its extensions folder are new.
    launchArgs: [folder, "--user-data-dir", join(work, "profile"), "--extensions-dir", join(work, "extensions"), "--disable-workspace-trust", "--skip-welcome", "--skip-release-notes", `--remote-debugging-port=${PORT}`],
  });
} catch (error) {
  console.error(`vscode: the recording failed: ${error?.message ?? error}`);
  failed = true;
}
running = false;
await watcher;

if (!failed && frames.length) {
  mkdirSync(out, { recursive: true });
  const version = readFileSync(join(scenes, "version.txt"), "utf8").trim();
  const saved = [];
  for (const [i, f] of frames.entries()) {
    // A screenshot of an editor has few colours: a PNG with a palette of them is a
    // quarter the size and exactly as sharp.
    const name = `vscode-${i + 1}.png`;
    const filter = "split[a][b];[a]palettegen=max_colors=160[p];[b][p]paletteuse=dither=none";
    const r = spawnSync("ffmpeg", ["-y", "-loglevel", "error", "-i", f.png, "-vf", filter, join(out, name)], { encoding: "utf8" });
    if (r.status !== 0) throw new Error(`ffmpeg: ${r.stderr}`);
    saved.push({ caption: f.caption, src: name });
  }
  writeFileSync(join(out, "vscode.json"), JSON.stringify({ name: "VS Code", version: `VS Code ${version}`, kind: "image", width: SIZE.width, height: SIZE.height, frames: saved }) + "\n");
  console.log(`vscode: ${saved.length} frames from VS Code ${version}`);
}
rmSync(work, { recursive: true, force: true });
process.exit(failed ? 1 : 0);
