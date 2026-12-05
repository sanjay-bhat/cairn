//! The `cairn.lines` section: which line of the program each instruction came from.
//!
//! An engine's stack trace names an instruction by its offset in the module. This section
//! lists, in order, the offsets where the place in the source changes, with the line and
//! column there, so the loader can turn a panic's frames into `file:line:column`
//! (decision 0034). It is a custom section, which an engine skips.
//!
//! Layout, all numbers unsigned LEB128: how many files, each file's name (length, then
//! UTF-8), how many entries, then for each entry the offset as a difference from the one
//! before, the file's number in that list, the line and the column (both from 1). A
//! program of one file has one; a project lists the files its code came from.

/// The section's name.
pub const NAME: &str = "cairn.lines";

/// A module's lines: the files they are in, and (offset in the module, file, line,
/// column) in order of offset, the file as its number in `files`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lines {
    pub files: Vec<String>,
    pub entries: Vec<(u32, u32, u32, u32)>,
}

fn uleb(mut n: u32, out: &mut Vec<u8>) {
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

/// Reads one number, moving `at` past it. `None` if the bytes run out or it's too large.
fn read_uleb(bytes: &[u8], at: &mut usize) -> Option<u32> {
    let mut value: u64 = 0;
    for shift in (0..35).step_by(7) {
        let byte = *bytes.get(*at)?;
        *at += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return u32::try_from(value).ok();
        }
    }
    None
}

/// Every section of `module`: (its id, where its header starts, where its contents start,
/// where it ends). Stops at the first thing that isn't a well-formed section.
fn sections(module: &[u8]) -> Vec<(u8, usize, usize, usize)> {
    let mut out = Vec::new();
    let mut at = 8;
    while at < module.len() {
        let start = at;
        let id = module[at];
        at += 1;
        let Some(size) = read_uleb(module, &mut at) else {
            break;
        };
        let end = at + size as usize;
        if end > module.len() {
            break;
        }
        out.push((id, start, at, end));
        at = end;
    }
    out
}

/// Where the `cairn.lines` section is in `module`: (its start, its data's start, its end).
fn find(module: &[u8]) -> Option<(usize, usize, usize)> {
    sections(module)
        .into_iter()
        .filter(|s| s.0 == 0)
        .find_map(|(_, start, contents, end)| {
            let mut at = contents;
            let length = read_uleb(module, &mut at)? as usize;
            (module.get(at..at + length)? == NAME.as_bytes()).then_some((start, at + length, end))
        })
}

/// The lines a module carries, if it has the section and it reads cleanly.
pub fn read(module: &[u8]) -> Option<Lines> {
    let (_, mut at, end) = find(module)?;
    let data = &module[..end];
    let names = read_uleb(data, &mut at)?;
    let mut files = Vec::new();
    for _ in 0..names {
        let length = read_uleb(data, &mut at)? as usize;
        files.push(String::from_utf8(data.get(at..at + length)?.to_vec()).ok()?);
        at += length;
    }
    let count = read_uleb(data, &mut at)?;
    let mut entries = Vec::new();
    let mut offset = 0u32;
    for _ in 0..count {
        offset = offset.checked_add(read_uleb(data, &mut at)?)?;
        let file = read_uleb(data, &mut at)?;
        if file as usize >= files.len() {
            return None;
        }
        entries.push((
            offset,
            file,
            read_uleb(data, &mut at)?,
            read_uleb(data, &mut at)?,
        ));
    }
    Some(Lines { files, entries })
}

/// `module` without its lines: what a release build ships.
pub fn without(module: &[u8]) -> Vec<u8> {
    match find(module) {
        Some((start, _, end)) => [&module[..start], &module[end..]].concat(),
        None => module.to_vec(),
    }
}

/// The section's bytes, to put at the end of a module that doesn't have one.
pub fn section(lines: &Lines) -> Vec<u8> {
    let mut entries = lines.entries.clone();
    entries.sort_unstable();
    entries.dedup_by_key(|e| e.0);
    let mut data = Vec::new();
    uleb(NAME.len() as u32, &mut data);
    data.extend(NAME.as_bytes());
    uleb(lines.files.len() as u32, &mut data);
    for file in &lines.files {
        uleb(file.len() as u32, &mut data);
        data.extend(file.as_bytes());
    }
    uleb(entries.len() as u32, &mut data);
    let mut last = 0;
    for (at, file, line, column) in entries {
        uleb(at - last, &mut data);
        uleb(file, &mut data);
        uleb(line, &mut data);
        uleb(column, &mut data);
        last = at;
    }
    let mut out = vec![0u8];
    uleb(data.len() as u32, &mut out);
    out.extend(data);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The smallest module there is: the magic number and the version.
    const EMPTY: [u8; 8] = [0, b'a', b's', b'm', 1, 0, 0, 0];

    #[test]
    fn what_is_written_is_what_is_read() {
        let lines = Lines {
            files: vec!["naïve.crn".to_string(), "src/b.crn".to_string()],
            entries: vec![(10, 0, 1, 1), (300, 1, 2, 17), (70_000, 0, 4_000, 200)],
        };
        let mut module = EMPTY.to_vec();
        // Another custom section first: only ours is ours.
        module.extend([0, 6, 5, b'o', b't', b'h', b'e', b'r']);
        let before = module.clone();
        module.extend(section(&lines));
        assert_eq!(read(&module), Some(lines));
        assert_eq!(without(&module), before);
        assert_eq!(read(&before), None);
        assert_eq!(without(&before), before);
    }

    #[test]
    fn entries_are_kept_in_order_with_one_per_offset() {
        let lines = Lines {
            files: vec!["a.crn".to_string()],
            entries: vec![(30, 0, 3, 1), (10, 0, 1, 1), (30, 0, 9, 9)],
        };
        let mut module = EMPTY.to_vec();
        module.extend(section(&lines));
        assert_eq!(
            read(&module).unwrap().entries,
            [(10, 0, 1, 1), (30, 0, 3, 1)]
        );
        // An entry in a file the list doesn't have is a damaged section.
        let mut bad = EMPTY.to_vec();
        bad.extend(section(&Lines {
            files: vec!["a.crn".to_string()],
            entries: vec![(1, 1, 1, 1)],
        }));
        assert_eq!(read(&bad), None);
    }

    #[test]
    fn bytes_that_are_not_a_module_have_no_lines() {
        for bytes in [
            &b""[..],
            &b"\0asm"[..],
            &[0, b'a', b's', b'm', 1, 0, 0, 0, 0, 200][..],
        ] {
            assert_eq!(read(bytes), None);
            assert_eq!(without(bytes), bytes);
        }
        // A section that says it has more entries than it holds.
        let mut cut = EMPTY.to_vec();
        let mut whole = section(&Lines {
            files: vec!["a.crn".into()],
            entries: vec![(1, 0, 1, 1), (2, 0, 2, 2)],
        });
        whole.truncate(whole.len() - 2);
        whole[1] -= 2;
        cut.extend(whole);
        assert_eq!(read(&cut), None);
    }
}
