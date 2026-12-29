//! Reading a file that has to be inside a folder: a project's own files, and whatever
//! `cairn mcp` is asked to read (the security review of 23 December 2026: a `cairn.toml`
//! that was a link out of the server's folder had its text quoted in the answer).
//!
//! A path looked at and then opened can be made to lead somewhere else in between. So the
//! file is opened first, and it is the opened file that is held to the folder: it has to be
//! the very file that the path, its links followed, has inside it.

use std::fs::{File, Metadata};
use std::io::{Error, ErrorKind, Read, Result};
use std::path::Path;

/// What a file outside the folder is refused with.
#[derive(Debug)]
struct LeadsOut;

impl std::fmt::Display for LeadsOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(
            "it is, or is reached through, a link that leads out of the folder it has to be inside",
        )
    }
}

impl std::error::Error for LeadsOut {}

/// Whether reading failed because the path leads out of the folder.
pub fn leads_out(e: &Error) -> bool {
    e.get_ref().is_some_and(|e| e.is::<LeadsOut>())
}

/// What to say of a link where `command` would write a file.
pub fn is_link(path: &Path, command: &str) -> Option<String> {
    let there = std::fs::symlink_metadata(path).ok()?;
    there.file_type().is_symlink().then(|| {
        format!(
            "error: {} is a link, and `{command}` writes only a file of its own: take the link away",
            path.display()
        )
    })
}

/// Writes what `command` made to `path`, and never through a link. A copied project brings its
/// links with it, and one named as the file made of it could lead to `~/.ssh/authorized_keys`:
/// what is written holds text that the project's author chose (Phase 7's audit, 7-7).
pub fn write(
    path: &Path,
    command: &str,
    made: impl AsRef<[u8]>,
) -> std::result::Result<(), String> {
    if let Some(why) = is_link(path, command) {
        return Err(why);
    }
    std::fs::write(path, made).map_err(|e| format!("error: can't write {}: {e}", path.display()))
}

/// The text of the file at `path`, which has to be inside `folder`.
pub fn read(folder: &Path, path: &Path) -> Result<String> {
    let mut text = String::new();
    open(folder, path)?.read_to_string(&mut text)?;
    Ok(text)
}

/// The same, as bytes.
pub fn read_bytes(folder: &Path, path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    open(folder, path)?.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn open(folder: &Path, path: &Path) -> Result<File> {
    let refused = || Error::new(ErrorKind::PermissionDenied, LeadsOut);
    let folder = std::fs::canonicalize(folder)?;
    // Opening a pipe waits for somebody to write to it.
    if !std::fs::metadata(path)?.is_file() {
        return Err(Error::new(ErrorKind::InvalidInput, "it isn't a file"));
    }
    let file = File::open(path)?;
    let real = std::fs::canonicalize(path)?;
    if !real.starts_with(&folder) {
        return Err(refused());
    }
    let there = std::fs::symlink_metadata(&real)?;
    // Asked again last: a folder on the way made a link since would have answered for
    // another file.
    let still = std::fs::canonicalize(&real)? == real;
    match still && same(&file.metadata()?, &there) {
        true => Ok(file),
        false => Err(refused()),
    }
}

/// Whether these are of one file.
#[cfg(unix)]
fn same(a: &Metadata, b: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a.is_file() && b.is_file() && a.dev() == b.dev() && a.ino() == b.ino()
}

/// Whether these are of one file, as far as the standard library says on this system: not
/// which file it is, but its kind, its size and its times.
#[cfg(not(unix))]
fn same(a: &Metadata, b: &Metadata) -> bool {
    a.is_file()
        && b.is_file()
        && a.len() == b.len()
        && a.created().ok() == b.created().ok()
        && a.modified().ok() == b.modified().ok()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn only_a_file_inside_the_folder_is_read() {
        let base = std::env::temp_dir().join(format!("cairn-inside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("root");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::create_dir_all(base.join("out")).unwrap();
        std::fs::write(base.join("out/secret"), "secret").unwrap();
        std::fs::write(root.join("a"), "a").unwrap();
        symlink("a", root.join("in")).unwrap();
        symlink("../out/secret", root.join("link")).unwrap();
        symlink("link", root.join("twice")).unwrap();
        symlink("../out", root.join("folder")).unwrap();
        symlink(&root, base.join("alias")).unwrap();

        assert_eq!(read(&root, &root.join("a")).unwrap(), "a");
        assert_eq!(read(&root, &root.join("in")).unwrap(), "a");
        assert_eq!(read(&base.join("alias"), &root.join("a")).unwrap(), "a");
        assert_eq!(read(&root, &base.join("alias/a")).unwrap(), "a");
        for out in ["link", "twice", "folder/secret", "../out/secret"] {
            let e = read(&root, &root.join(out)).unwrap_err();
            assert!(leads_out(&e), "{out}: {e}");
        }
        assert!(!leads_out(&read(&root, &root.join("missing")).unwrap_err()));
        assert!(read(&root, &root.join("sub")).is_err());

        // A link that changes all the while: whatever is read is the file inside.
        let turning = root.join("turning");
        let stop = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                let next = root.join("next");
                for to in ["../out/secret", "a"].iter().cycle() {
                    if stop.load(std::sync::atomic::Ordering::Relaxed) {
                        break;
                    }
                    symlink(to, &next).unwrap();
                    std::fs::rename(&next, &turning).unwrap();
                }
            });
            for _ in 0..3_000 {
                if let Ok(text) = read(&root, &turning) {
                    assert_eq!(text, "a");
                }
            }
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        let _ = std::fs::remove_dir_all(&base);
    }
}
