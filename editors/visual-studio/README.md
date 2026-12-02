# Cairn in Visual Studio (untested, highlighting only)

There is no extension for Visual Studio yet, and so no language server there: Visual Studio needs a compiled extension (C#, built on Windows) to start one, which this repository doesn't have.

Highlighting works without an extension, because Visual Studio reads TextMate grammars from a folder. This hasn't been tried; it's written from Microsoft's documentation.

1. Make the folder `%USERPROFILE%\.vs\Extensions\cairn\Syntaxes`.
2. Copy `editors/textmate/cairn.tmLanguage.json` into it.
3. Restart Visual Studio. Files ending in `.crn` are coloured.

For errors, hover and the rest on Windows, VS Code with the Cairn extension is the supported way today.
