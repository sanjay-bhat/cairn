//! `examples/17-orders` as it would be run: migrated by the command, started as a server, two
//! of them on one database, and asked many things at once, reading and writing. What it is
//! asked, and what has to be so of the answers, is `tests/host/orders-requests.mjs`.

use std::path::Path;
use std::process::Command;

#[test]
fn the_orders_example_serves_many_at_once_from_one_database() {
    let Some(node) = super::node() else {
        return;
    };
    if !cfg!(unix) {
        eprintln!("skipped: the script stops the server with a signal");
        return;
    }
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let from = top.join("examples/17-orders");
    let dir = std::env::temp_dir().join(format!("cairn-db-example-{}", std::process::id()));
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
        .arg(top.join("tests/host/orders-requests.mjs"))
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
