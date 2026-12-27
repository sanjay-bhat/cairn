//! The examples with a database, as they would be run: migrated by the command and started as
//! a server. `examples/17-orders` is two of them on one database, asked many things at once;
//! `examples/18-help-desk` has a model that has been taken over. What each is asked, and what
//! has to be so of the answers, is `tests/host/orders-requests.mjs` and
//! `help-desk-requests.mjs`.

use std::path::Path;
use std::process::Command;

#[test]
fn the_orders_example_serves_many_at_once_from_one_database() {
    asked("17-orders", "orders-requests.mjs");
}

#[test]
fn a_model_that_is_taken_over_reaches_the_customers_own_orders_and_no_others() {
    asked("18-help-desk", "help-desk-requests.mjs");
}

/// Runs `script` on a copy of `example`, which has to say `ok`.
fn asked(example: &str, script: &str) {
    let Some(node) = super::node() else {
        return;
    };
    if !cfg!(unix) {
        eprintln!("skipped: the script stops the server with a signal");
        return;
    }
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let from = top.join("examples").join(example);
    let dir = std::env::temp_dir().join(format!("cairn-db-{example}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    for part in ["db", "src"] {
        std::fs::create_dir_all(dir.join(part)).unwrap();
        for file in std::fs::read_dir(from.join(part)).unwrap() {
            let file = file.unwrap();
            std::fs::copy(file.path(), dir.join(part).join(file.file_name())).unwrap();
        }
    }
    std::fs::copy(from.join("cairn.toml"), dir.join("cairn.toml")).unwrap();
    let out = Command::new(&node)
        .arg(top.join("tests/host").join(script))
        .args(["--", env!("CARGO_BIN_EXE_cairn")])
        .current_dir(&dir)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && said.trim() == "ok",
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::remove_dir_all(&dir).ok();
}
