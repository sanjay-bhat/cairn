# Cairn in JetBrains IDEs (UNTESTED)

There is no packaged plugin yet. Two things that JetBrains IDEs (IntelliJ IDEA, Rider, WebStorm, CLion, RustRover) already have get most of the way. Neither has been tried: these steps are written from JetBrains' and LSP4IJ's documentation.

## Highlighting

JetBrains IDEs read TextMate bundles, and a VS Code extension folder is one.

1. **Settings › Editor › TextMate Bundles › +**.
2. Choose the `editors/vscode` folder of this repository.

Files ending in `.crn` are then coloured with the TextMate grammar.

## Errors, hover and the rest

Install the [LSP4IJ](https://plugins.jetbrains.com/plugin/23257-lsp4ij) plugin (it works in the free editions), then add a server in **Settings › Languages & Frameworks › Language Servers › +**:

- **Name:** Cairn
- **Command:** `cairn lsp`
- **Mappings › File name patterns:** `*.crn`, language id `cairn`

## What a real plugin would add

A file type with an icon, and no setting up by hand. That's a Kotlin plugin built with Gradle, which this repository doesn't have yet.
