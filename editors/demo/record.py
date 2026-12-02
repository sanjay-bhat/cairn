#!/usr/bin/env python3
"""Records the terminal editors showing Cairn, for the website (decision 0029).

    python3 editors/demo/record.py [neovim helix emacs vim]

Each editor is started for real, in a terminal this script emulates (the `pyte` library:
`pip install pyte`). Keys are sent to it as a person would press them, and what it draws
on the screen is saved, cell by cell with its colours, as frames in site/editors/<name>.json.
Nothing in a frame is drawn by hand: it's the editor's own output.

CAIRN is the `cairn` to use (default: target/debug/cairn); HELIX and EMACS name those
editors if they aren't on the PATH. Each editor gets settings of its own in a temporary
directory, laid out as editors/README.md says to set it up.
"""
import json, os, pty, re, select, shutil, struct, subprocess, sys, tempfile, time, fcntl, termios

import pyte

HERE = os.path.dirname(os.path.abspath(__file__))
EDITORS = os.path.dirname(HERE)
ROOT = os.path.dirname(EDITORS)
OUT = os.path.join(ROOT, "site", "editors")
CAIRN = os.path.abspath(os.environ.get("CAIRN", os.path.join(ROOT, "target", "debug", "cairn")))
COLS, ROWS = 84, 22

PROGRAM = '''record Cell(int Row, int Col);

/// Twice the number.
int Double(int n) => n * 2;

int? Find(List<int> xs) {
    return null;
}

let total = Double(Cell(1, 2).Row);
Console.Print($"sum {total}");
'''

# The sixteen colours a terminal names, as most dark terminals show them.
NAMED = {
    "black": "#1d1f21", "red": "#e06c75", "green": "#98c379", "brown": "#e5c07b", "blue": "#61afef",
    "magenta": "#c678dd", "cyan": "#56b6c2", "white": "#d0d0d0", "brightblack": "#7f848e",
    "brightred": "#ff7b86", "brightgreen": "#b5e890", "brightbrown": "#ffd68a", "brightblue": "#82c4ff",
    "brightmagenta": "#de9cf5", "brightcyan": "#7fd8e4", "brightwhite": "#ffffff",
}


def colour(value, bold=False):
    if value == "default":
        return None
    if value in NAMED:
        return NAMED["bright" + value] if bold and ("bright" + value) in NAMED and value != "white" else NAMED[value]
    if len(value) == 6:
        return "#" + value
    return None


class Screen(pyte.Screen):
    """pyte's screen, tolerant of the private sequences Vim sends (`CSI > 4 ; 2 m` sets a
    keyboard mode, which shares its last letter with "set colours")."""

    def select_graphic_rendition(self, *attrs, private=False):
        if not private:
            super().select_graphic_rendition(*attrs)


class Session:
    """An editor running in an emulated terminal."""

    def __init__(self, argv, env, cwd=None):
        self.screen = Screen(COLS, ROWS)
        self.stream = pyte.ByteStream(self.screen)
        self.frames = []
        self.pending = b""
        pid, self.fd = pty.fork()
        if pid == 0:
            # Started in the file's folder, so the editor shows `main.crn`, not a long path.
            if cwd:
                os.chdir(cwd)
            os.execvpe(argv[0], argv, env)
        self.pid = pid
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))

    def wait(self, seconds):
        end = time.time() + seconds
        while time.time() < end:
            ready, _, _ = select.select([self.fd], [], [], 0.05)
            if ready:
                try:
                    data = os.read(self.fd, 65536)
                except OSError:
                    return
                if not data:
                    return
                # Questions to the terminal about what it can do (device control strings)
                # aren't something to draw: a real terminal answers them or stays silent.
                data = self.pending + data
                self.pending = b""
                data = re.sub(rb"\x1bP.*?\x1b\\", b"", data, flags=re.S)
                cut = data.rfind(b"\x1bP")
                if cut != -1:
                    data, self.pending = data[:cut], data[cut:]
                self.stream.feed(data)
                # Editors ask the terminal where the cursor is and what it can do, and
                # wait for an answer before they draw.
                if b"\x1b[6n" in data:
                    os.write(self.fd, b"\x1b[%d;%dR" % (self.screen.cursor.y + 1, self.screen.cursor.x + 1))
                if b"\x1b[c" in data or b"\x1b[0c" in data:
                    os.write(self.fd, b"\x1b[?62;22c")
                # "What colour is your background, and your text?": a dark terminal's.
                if b"\x1b]11;?" in data:
                    os.write(self.fd, b"\x1b]11;rgb:1515/1717/1c1c\x1b\\")
                # "Are you dark or light?" (how newer editors ask): dark.
                if b"\x1b[?996n" in data:
                    os.write(self.fd, b"\x1b[?997;1n")
                # "Are you there?", sent after a question to mark where the answers end.
                if b"\x1b[5n" in data:
                    os.write(self.fd, b"\x1b[0n")
                if b"\x1b]10;?" in data:
                    os.write(self.fd, b"\x1b]10;rgb:d7d7/dada/e0e0\x1b\\")

    def until(self, text, seconds=20):
        """Waits until `text` is on the screen."""
        end = time.time() + seconds
        while time.time() < end:
            self.wait(0.2)
            if any(text in line for line in self.screen.display):
                return True
        raise SystemExit(f"timed out waiting for {text!r} on the screen:\n" + "\n".join(self.screen.display))

    def send(self, keys, pause=0.6):
        os.write(self.fd, keys.encode())
        self.wait(pause)

    def snap(self, caption):
        """Saves the screen as it is now."""
        lines = []
        for y in range(ROWS):
            row, runs = self.screen.buffer[y], []
            for x in range(COLS):
                ch = row[x]
                fg, bg = colour(ch.fg, ch.bold), colour(ch.bg)
                if ch.reverse:
                    fg, bg = bg or "#15171c", fg or "#d7dae0"
                if x == self.screen.cursor.x and y == self.screen.cursor.y and not self.screen.cursor.hidden:
                    fg, bg = "#15171c", "#d7dae0"
                style = [fg, bg, int(ch.bold), int(ch.italics), int(ch.underscore)]
                data = ch.data or " "
                if runs and runs[-1][1:] == style:
                    runs[-1][0] += data
                else:
                    runs.append([data] + style)
            # Nothing to say about trailing blank space.
            while runs and runs[-1][0].strip() == "" and runs[-1][2] is None:
                runs.pop()
            lines.append(runs)
        # The colour most of the screen is: what the page paints behind the frame.
        counts = {}
        for runs in lines:
            for run in runs:
                if run[2]:
                    counts[run[2]] = counts.get(run[2], 0) + len(run[0])
        covered = max(counts.values(), default=0)
        background = max(counts, key=counts.get) if covered > COLS * ROWS / 2 else None
        self.frames.append({"caption": caption, "background": background, "lines": lines})

    def close(self):
        try:
            os.kill(self.pid, 9)
        except OSError:
            pass
        try:
            os.waitpid(self.pid, 0)
        except OSError:
            pass
        os.close(self.fd)


def environment(work, extra=None):
    env = {
        "PATH": os.path.dirname(CAIRN) + ":" + os.environ["PATH"],
        "HOME": os.path.join(work, "home"),
        "XDG_CONFIG_HOME": os.path.join(work, "config"),
        "XDG_DATA_HOME": os.path.join(work, "data"),
        "XDG_STATE_HOME": os.path.join(work, "state"),
        "XDG_CACHE_HOME": os.path.join(work, "cache"),
        "TERM": "xterm-256color",
        "COLORTERM": "truecolor",
        "LANG": "en_US.UTF-8",
        "LC_ALL": "en_US.UTF-8",
    }
    for key in ("HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"):
        os.makedirs(env[key], exist_ok=True)
    env.update(extra or {})
    return env


def parser_library(work):
    out = os.path.join(work, "cairn.so")
    src = os.path.join(EDITORS, "tree-sitter-cairn", "src")
    subprocess.run(["cc", "-shared", "-fPIC", "-O1", "-I", src, os.path.join(src, "parser.c"), "-o", out], check=True)
    return out


def version(argv):
    out = subprocess.run(argv, capture_output=True, text=True).stdout.strip().splitlines()
    return out[0] if out else ""


def neovim(work, file):
    lib = parser_library(work)
    site = os.path.join(work, "nvim-site")
    os.makedirs(os.path.join(site, "parser"))
    shutil.copy(lib, os.path.join(site, "parser", "cairn.so"))
    init = os.path.join(work, "init.lua")
    with open(init, "w") as f:
        f.write(f'''-- What editors/README.md says to put in init.lua, plus showing errors beside the line.
vim.opt.runtimepath:prepend("{os.path.join(EDITORS, "neovim")}")
vim.opt.runtimepath:prepend("{site}")
vim.lsp.enable("cairn")
vim.diagnostic.config({{ virtual_text = true }})
vim.o.winborder = "rounded" -- a frame round pop-ups, so they stand apart from the code
vim.o.number = true
vim.o.swapfile = false
vim.o.shada = ""
''')
    s = Session(["nvim", "-u", init, os.path.basename(file)], environment(work), cwd=work)
    s.until("null")
    s.until("Cairn has no")
    s.snap("Neovim opens the file: tree-sitter colours it, and the compiler's error arrives from cairn lsp.")
    s.send("10G", 0.3)
    s.send("fD", 0.3)
    s.send("K", 1.2)
    s.until("Twice the number")
    s.snap("K on Double shows its declaration and doc comment.")
    s.send("\x1b", 0.3)
    s.send("7G", 0.2)
    s.send("fn", 0.3)
    s.send("gra", 1.2)
    s.until("None")
    s.snap("gra on the error offers the compiler's fix.")
    s.send("1\r", 1.5)
    s.until("return None")
    s.wait(1.0)
    s.snap("The fix is applied, and the error is gone.")
    s.close()
    return {"name": "Neovim", "version": version(["nvim", "--version"]), "frames": s.frames}


def helix(work, file):
    hx = os.environ.get("HELIX", "hx")
    lib = parser_library(work)
    config = os.path.join(work, "config", "helix")
    os.makedirs(os.path.join(config, "runtime", "grammars"))
    shutil.copy(os.path.join(EDITORS, "helix", "languages.toml"), os.path.join(config, "languages.toml"))
    shutil.copytree(os.path.join(EDITORS, "helix", "queries"), os.path.join(config, "runtime", "queries"))
    shutil.copy(lib, os.path.join(config, "runtime", "grammars", "cairn.so"))
    with open(os.path.join(config, "config.toml"), "w") as f:
        f.write('[editor]\ntrue-color = true\nend-of-line-diagnostics = "hint"\n[editor.inline-diagnostics]\ncursor-line = "error"\nother-lines = "error"\n')
    s = Session([hx, os.path.basename(file)], environment(work), cwd=work)
    s.until("null")
    s.until("Cairn has no")
    s.snap("Helix opens the file: tree-sitter colours it, and the compiler's error arrives from cairn lsp.")
    s.send("10gg", 0.3)
    s.send("fD", 0.3)
    s.send(" k", 1.2)
    s.until("Twice the number")
    s.snap("Space k on Double shows its declaration and doc comment.")
    s.send("\x1b", 0.3)
    s.send("7gg", 0.2)
    s.send("gl", 0.2)  # the end of the line
    s.send("hh", 0.3)  # back onto `null`
    s.send(" a", 1.2)
    s.until("Use")
    s.snap("Space a on the error offers the compiler's fix.")
    s.send("\r", 1.5)
    s.until("return None")
    s.wait(1.0)
    s.snap("The fix is applied, and the error is gone.")
    s.close()
    return {"name": "Helix", "version": version([hx, "--version"]), "frames": s.frames}


def emacs(work, file):
    emacs_bin = next((e for e in (os.environ.get("EMACS"), "emacs", "/Applications/Emacs.app/Contents/MacOS/Emacs") if e and shutil.which(e)), None)
    if not emacs_bin:
        raise SystemExit("no emacs")
    grammars = os.path.join(work, "grammars")
    os.makedirs(grammars)
    shutil.copy(parser_library(work), os.path.join(grammars, "libtree-sitter-cairn.dylib" if sys.platform == "darwin" else "libtree-sitter-cairn.so"))
    init = os.path.join(work, "init.el")
    with open(init, "w") as f:
        f.write(f''';;; -*- lexical-binding: t; -*-
;; What editors/README.md says to put in your init file.
(setq treesit-extra-load-path '("{grammars}"))
(load "{os.path.join(EDITORS, "emacs", "cairn-mode.el")}")
(add-hook 'cairn-mode-hook #'eglot-ensure)
(setq inhibit-startup-screen t make-backup-files nil auto-save-default nil create-lockfiles nil)
(menu-bar-mode -1)
(global-display-line-numbers-mode 1)
(load-theme 'modus-vivendi t)
;; Room below for a declaration and its doc comment.
(setq eldoc-echo-area-use-multiline-p 4 max-mini-window-height 5)
''')
    s = Session([emacs_bin, "-nw", "-Q", "-l", init, os.path.basename(file)], environment(work), cwd=work)
    s.until("null")
    s.wait(4.0)
    s.send("\x1b<", 0.3)  # M-<
    s.send("\x1bgg7\r", 0.5)  # M-g g 7
    s.send("\x1bf\x1bf\x1bb", 1.5)  # onto `null`
    s.until("Cairn has no")
    s.snap("Emacs opens the file in cairn-ts-mode, and Eglot shows the compiler's error from cairn lsp.")
    s.send("\x1bgg10\r", 0.5)
    s.send("\x1bf\x1bf\x1bf\x1bb", 2.0)  # onto `Double`
    s.until("int Double(int n)  ", 15)
    s.snap("With the cursor on Double, its declaration shows at the bottom.")
    s.send("\x1bgg7\r", 0.5)
    s.send("\x1bf\x1bf\x1bb", 0.8)
    s.send("\x1bxeglot-code-action-quickfix\r", 2.5)
    s.until("return None")
    s.wait(1.5)
    s.snap("M-x eglot-code-action-quickfix applies the compiler's fix, and the error is gone.")
    s.close()
    return {"name": "Emacs", "version": version([emacs_bin, "--version"]), "frames": s.frames}


def vim(work, file):
    vimrc = os.path.join(work, "vimrc")
    with open(vimrc, "w") as f:
        f.write(f'''" What editors/README.md says to put in your vimrc.
set nocompatible
set runtimepath^={os.path.join(EDITORS, "vim")}
filetype plugin indent on
syntax on
set number noswapfile viminfo= background=dark t_Co=256
''')
    # Vim has no language server of its own: this shows colours and indentation.
    messy = file.replace("main.crn", "messy.crn")
    with open(messy, "w") as f:
        f.write("record Cell(int Row, int Col);\n\n/// Twice the number.\nint Double(int n) => n * 2;\n\nint? Find(List<int> xs) {\nforeach (x in xs) {\nif (x > 2) {\nreturn Some(x);\n}\n}\nreturn None;\n}\n\nlet total = Double(Cell(1, 2).Row);\nConsole.Print($\"sum {total}\");\n")
    s = Session(["vim", "-u", vimrc, os.path.basename(messy)], environment(work), cwd=work)
    s.until("Console")
    s.snap("Vim opens the file and colours it. The function's body has lost its indentation.")
    s.send("gg=G", 1.2)
    s.send("gg", 0.4)
    s.until("        if (x > 2)")
    s.snap("gg=G indents it again, the way cairn fmt does.")
    s.close()
    return {"name": "Vim", "version": version(["vim", "--version"]), "frames": s.frames}


RECORDERS = {"neovim": neovim, "helix": helix, "emacs": emacs, "vim": vim}

if __name__ == "__main__":
    if not os.path.exists(CAIRN):
        raise SystemExit(f"no cairn at {CAIRN}: build it with `cargo build -p cairn`, or set CAIRN")
    os.makedirs(OUT, exist_ok=True)
    for name in sys.argv[1:] or list(RECORDERS):
        with tempfile.TemporaryDirectory() as work:
            file = os.path.join(work, "main.crn")
            with open(file, "w") as f:
                f.write(PROGRAM)
            recording = RECORDERS[name](work, file)
        recording.update({"cols": COLS, "rows": ROWS, "kind": "terminal"})
        with open(os.path.join(OUT, name + ".json"), "w") as f:
            json.dump(recording, f, separators=(",", ":"), ensure_ascii=False)
            f.write("\n")
        print(f"{name}: {len(recording['frames'])} frames from {recording['version']}")
