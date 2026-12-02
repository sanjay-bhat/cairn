//! Tells Zed how to start Cairn's language server: `cairn lsp`, found on the PATH.
//! UNTESTED: written from Zed's documentation, not yet built or run in Zed.

use zed_extension_api::{self as zed, LanguageServerId, Result};

struct CairnExtension;

impl zed::Extension for CairnExtension {
    fn new() -> Self {
        CairnExtension
    }

    fn language_server_command(
        &mut self,
        _id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<zed::Command> {
        let command = worktree.which("cairn").ok_or_else(|| {
            "the `cairn` command isn't on your PATH: install it from https://cairnlang.ing"
                .to_string()
        })?;
        Ok(zed::Command {
            command,
            args: vec!["lsp".to_string()],
            env: Default::default(),
        })
    }
}

zed::register_extension!(CairnExtension);
