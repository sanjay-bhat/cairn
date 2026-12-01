//! The compiler for the browser: `compiler.wasm`, which the playground loads.
//!
//! No bindings generator: the module exports a handful of plain functions, and
//! `site/play/compiler.mjs` is the JavaScript side. Text goes in as UTF-8 that the caller
//! writes into memory from `cairn_alloc`; what comes back waits in two slots, a JSON
//! report and (after a build) the program's WebAssembly, until the next request.

use cairn_compiler::codegen;
use cairn_compiler::db::Database;
use cairn_compiler::diag::{json_str, Diagnostic, Severity, SourceFile};
use cairn_compiler::syntax::format::format;
use std::cell::RefCell;

/// What a request produced: the report, and the module if one was built.
pub struct Reply {
    pub json: String,
    pub wasm: Vec<u8>,
}

fn count(n: usize, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else {
        format!("{n} {word}s")
    }
}

/// The report `cairn check` gives, as text and as data, for one file.
fn report(name: &str, text: &str, diags: &[Diagnostic], extra: &str) -> String {
    let source = SourceFile::new(name.to_string(), text.to_string());
    let errors = diags.iter().filter(|d| d.is_error()).count();
    let warnings = diags
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .count();
    let mut rendered = String::new();
    for d in diags {
        rendered.push_str(&d.render(&source));
        rendered.push('\n');
    }
    rendered.push_str(&match (errors, warnings) {
        (0, 0) => "Checked 1 file: no errors.\n".to_string(),
        (e, 0) => format!("Checked 1 file: {}.\n", count(e, "error")),
        (0, w) => format!("Checked 1 file: no errors, {}.\n", count(w, "warning")),
        (e, w) => format!(
            "Checked 1 file: {}, {}.\n",
            count(e, "error"),
            count(w, "warning")
        ),
    });
    let list: Vec<String> = diags.iter().map(|d| d.to_json(&source)).collect();
    format!(
        "{{\"errors\":{errors},\"warnings\":{warnings},\"text\":{},\"diagnostics\":[{}]{extra}}}",
        json_str(&rendered),
        list.join(",")
    )
}

/// Checks a program and, if `build` and it has no errors, compiles it.
pub fn check(name: &str, text: &str, build: bool) -> Reply {
    let mut db = Database::new();
    db.set_file(name, text);
    let diags = db.diagnostics(name);
    if !build || diags.iter().any(Diagnostic::is_error) {
        return Reply {
            json: report(name, text, &diags, ",\"built\":false"),
            wasm: Vec::new(),
        };
    }
    match db.build(name) {
        Ok(wasm) => {
            let runs = codegen::has_entry(&wasm);
            Reply {
                json: report(
                    name,
                    text,
                    &diags,
                    &format!(",\"built\":true,\"runs\":{runs},\"bytes\":{}", wasm.len()),
                ),
                wasm: wasm.to_vec(),
            }
        }
        // What checks but doesn't compile yet (a feature from a later phase): the
        // warnings from checking, then why it didn't build.
        Err(why) => {
            let mut all: Vec<Diagnostic> = diags.iter().cloned().collect();
            all.extend(why.iter().cloned());
            Reply {
                json: report(name, text, &all, ",\"built\":false"),
                wasm: Vec::new(),
            }
        }
    }
}

/// Formats a program: the new text, or why it was left alone.
pub fn format_source(name: &str, text: &str) -> Reply {
    let json = match format(text) {
        Ok(out) => format!("{{\"ok\":true,\"text\":{}}}", json_str(&out)),
        Err(diags) => {
            let source = SourceFile::new(name.to_string(), text.to_string());
            let mut rendered = String::new();
            for d in diags.iter().filter(|d| d.is_error()) {
                rendered.push_str(&d.render(&source));
                rendered.push('\n');
            }
            format!("{{\"ok\":false,\"text\":{}}}", json_str(&rendered))
        }
    };
    Reply {
        json,
        wasm: Vec::new(),
    }
}

/// The loader a compiled program runs with, for a module the caller already holds.
pub fn loader() -> String {
    codegen::loader_js("program.wasm")
}

/// The compiler's version, as `cairn --version` would say it.
pub fn version() -> &'static str {
    // The website's build sets CAIRN_VERSION from the release, as the `cairn` command's
    // does; a local build has the crate's version.
    match option_env!("CAIRN_VERSION") {
        Some(v) => v,
        None => env!("CARGO_PKG_VERSION"),
    }
}

// ------------------------------------------------------------------ the exported surface

thread_local! {
    static OUT: RefCell<[Vec<u8>; 2]> = const { RefCell::new([Vec::new(), Vec::new()]) };
}

fn keep(reply: Reply) {
    OUT.with(|o| *o.borrow_mut() = [reply.json.into_bytes(), reply.wasm]);
}

/// # Safety
/// `ptr` must come from `cairn_alloc(len)` and hold `len` written bytes.
unsafe fn take(ptr: *mut u8, len: usize) -> String {
    let bytes = if len == 0 {
        Vec::new()
    } else {
        Vec::from_raw_parts(ptr, len, len)
    };
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Memory for the caller to write `len` bytes of text into. The request that takes the
/// text frees it.
#[no_mangle]
pub extern "C" fn cairn_alloc(len: usize) -> *mut u8 {
    let mut bytes = vec![0u8; len];
    let ptr = bytes.as_mut_ptr();
    std::mem::forget(bytes);
    ptr
}

/// Checks (and with `build` not 0, compiles) the program. Slot 0 gets the report, slot 1
/// the module.
///
/// # Safety
/// Each pointer must come from `cairn_alloc` with its length, fully written.
#[no_mangle]
pub unsafe extern "C" fn cairn_check(
    name: *mut u8,
    name_len: usize,
    text: *mut u8,
    text_len: usize,
    build: u32,
) {
    let (name, text) = (take(name, name_len), take(text, text_len));
    keep(check(&name, &text, build != 0));
}

/// Formats the program. Slot 0 gets `{ ok, text }`.
///
/// # Safety
/// Each pointer must come from `cairn_alloc` with its length, fully written.
#[no_mangle]
pub unsafe extern "C" fn cairn_format(
    name: *mut u8,
    name_len: usize,
    text: *mut u8,
    text_len: usize,
) {
    let (name, text) = (take(name, name_len), take(text, text_len));
    keep(format_source(&name, &text));
}

/// Puts the loader's JavaScript in slot 0.
#[no_mangle]
pub extern "C" fn cairn_loader() {
    keep(Reply {
        json: loader(),
        wasm: Vec::new(),
    });
}

/// Puts the compiler's version in slot 0.
#[no_mangle]
pub extern "C" fn cairn_version() {
    keep(Reply {
        json: version().to_string(),
        wasm: Vec::new(),
    });
}

/// Where a slot's bytes are. Good until the next request.
#[no_mangle]
pub extern "C" fn cairn_out_ptr(slot: u32) -> *const u8 {
    OUT.with(|o| o.borrow()[(slot as usize).min(1)].as_ptr())
}

/// How many bytes a slot holds.
#[no_mangle]
pub extern "C" fn cairn_out_len(slot: u32) -> usize {
    OUT.with(|o| o.borrow()[(slot as usize).min(1)].len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_good_program_is_checked_and_built() {
        let r = check("main.crn", "Console.Print(1 + 2);\n", true);
        assert!(r.json.contains("\"errors\":0"), "{}", r.json);
        assert!(
            r.json.contains("\"built\":true,\"runs\":true"),
            "{}",
            r.json
        );
        assert_eq!(&r.wasm[..4], b"\0asm");
        // Checking alone builds nothing.
        let r = check("main.crn", "Console.Print(1 + 2);\n", false);
        assert!(r.wasm.is_empty() && r.json.contains("\"built\":false"));
    }

    #[test]
    fn a_wrong_program_gets_the_report_cairn_check_gives() {
        let r = check("main.crn", "let x: int = \"no\";\n", true);
        assert!(r.wasm.is_empty());
        assert!(r.json.contains("\"errors\":1"), "{}", r.json);
        assert!(r.json.contains("error[C0204]"), "{}", r.json);
        assert!(r.json.contains("--> main.crn:1:14"), "{}", r.json);
        assert!(r.json.contains("Checked 1 file: 1 error."), "{}", r.json);
    }

    #[test]
    fn formatting_gives_the_text_or_the_reason() {
        let r = format_source("main.crn", "let  x=1;\n");
        assert_eq!(r.json, "{\"ok\":true,\"text\":\"let x = 1;\\n\"}");
        let r = format_source("main.crn", "let s = \"open;\n");
        assert!(r.json.starts_with("{\"ok\":false") && r.json.contains("C0102"));
    }

    #[test]
    fn the_exported_functions_pass_text_through_memory() {
        let send = |s: &str| {
            let p = cairn_alloc(s.len());
            unsafe { std::ptr::copy_nonoverlapping(s.as_ptr(), p, s.len()) };
            (p, s.len())
        };
        let (n, nl) = send("a.crn");
        let (t, tl) = send("Console.Print(\"héllo\");\n");
        unsafe { cairn_check(n, nl, t, tl, 1) };
        let out = |slot| unsafe {
            std::slice::from_raw_parts(cairn_out_ptr(slot), cairn_out_len(slot)).to_vec()
        };
        assert!(String::from_utf8(out(0))
            .unwrap()
            .contains("\"built\":true"));
        assert_eq!(&out(1)[..4], b"\0asm");
        cairn_loader();
        assert!(String::from_utf8(out(0))
            .unwrap()
            .contains("export async function instantiate"));
    }
}
