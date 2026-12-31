//! Finding a project on disk (decision 0039): the nearest `cairn.toml`, the files under its
//! `src/` and `tests/`, and the namespace each folder gives.

use crate::inside;
use cairn_compiler::broken::Broken;
use cairn_compiler::lock::{self, Leads, Lock};
pub use cairn_compiler::manifest::capabilities;
use cairn_compiler::manifest::{read as read_manifest, Manifest};
use cairn_compiler::packages::Used;
use cairn_compiler::project::{Layout, Role};
use std::cell::RefCell;
use std::path::{Component, Path, PathBuf};

/// A project found on disk.
#[derive(Debug)]
pub struct Found {
    /// The folder that holds `cairn.toml`.
    pub root: PathBuf,
    /// The package's name, from its manifest.
    pub name: String,
    /// Its files and those of its packages, each by the path the commands report it under.
    pub layout: Layout,
    /// The folder of each of its packages, in the order of `layout.packages`.
    pub packages: Vec<PathBuf>,
    /// Its `cairn.lock`, if it has one.
    pub lock: Option<Lock>,
    /// What its manifest grants a run and a test run (decision 0063).
    pub run_grant: Vec<String>,
    pub test_grant: Vec<String>,
    /// The secrets it names for a run, and where each may go (decision 0100).
    pub run_secrets: Vec<(String, String)>,
    /// The models it names, as `[llm.<name>]` has them (decision 0114).
    pub models: Vec<cairn_compiler::services::Model>,
    /// Its database's file, from `root` (decision 0113).
    pub database: Option<cairn_compiler::services::Database>,
    /// The JavaScript modules its manifest lists, and where each comes from.
    pub modules: Vec<(String, cairn_compiler::manifest::Source)>,
}

impl Found {
    /// The text of one of the project's files, or its packages', by the path its layout has.
    /// It is read from inside the folder of the package it is of or not at all.
    pub fn read(&self, path: &str) -> std::io::Result<String> {
        let member = self.layout.index(path).map(|i| &self.layout.members[i]);
        let package = member.and_then(|m| m.package.checked_sub(1));
        let root = package.map_or(&self.root, |k| &self.packages[k]);
        inside::read(root, Path::new(path))
    }
}

/// Holds what npm installed to the npm packages the project's `[modules]` pins (decision
/// 0068, item 10), from `package-lock.json` and `node_modules` beside its `cairn.toml`.
pub fn pins(found: &Found) -> Result<(), Broken> {
    let toml = found.root.join("cairn.toml");
    let broken = |why: String| Broken::new(&relative(&here(&found.root), &toml), why);
    let lock = match inside::read(&found.root, &found.root.join("package-lock.json")) {
        Err(e) if inside::leads_out(&e) => {
            return Err(broken(format!("can't read `package-lock.json`: {e}")));
        }
        read => read.ok(),
    };
    let installed = |npm: &str| {
        let folder = found.root.join("node_modules").join(npm);
        // A package's folder that is a link (`npm link` makes one, and leaves the lock as it
        // was) is said so, for the check to refuse: its `package.json` is read through it.
        let linked = std::fs::symlink_metadata(&folder).is_ok_and(|m| m.file_type().is_symlink());
        if linked {
            return Some("{\"cairn:link\":true}".to_string());
        }
        match inside::read(&found.root, &folder.join("package.json")) {
            Err(e) if inside::leads_out(&e) => Some("{\"cairn:link\":true}".to_string()),
            read => read.ok(),
        }
    };
    cairn_compiler::manifest::check_pins(
        &found.modules,
        lock.as_deref(),
        &installed,
        lock_above(&found.root).as_deref(),
    )
    .map_err(broken)
}

/// Every module that a run of the project may hand over, each with the folder it is from: its
/// own, and the files of its packages (decision 0146).
pub fn handed(found: &Found) -> Vec<(String, cairn_compiler::manifest::Source, PathBuf)> {
    let all = found.layout.handed().into_iter();
    all.map(|(name, from, folder)| (name, from, folder.map_or(found.root.clone(), PathBuf::from)))
        .collect()
}

/// The folder paths are shown from, or `otherwise`.
fn here(otherwise: &Path) -> PathBuf {
    std::env::current_dir()
        .and_then(std::fs::canonicalize)
        .unwrap_or_else(|_| otherwise.to_path_buf())
}

/// The lock files another package manager or an npm workspace keeps.
pub const OTHER_LOCKS: &[&str] = &[
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
    "package-lock.json",
];

/// Where there is no `package-lock.json` beside a project's `cairn.toml`: a lock file in
/// it, or in a folder above it no higher than one holding a `.git`, as a path from it.
fn lock_above(root: &Path) -> Option<String> {
    if root.join("package-lock.json").is_file() {
        return None;
    }
    let mut dir = Some(root);
    let mut up = String::new();
    while let Some(d) = dir {
        for name in OTHER_LOCKS {
            if (d != root || *name != "package-lock.json") && d.join(name).is_file() {
                return Some(format!("{up}{name}"));
            }
        }
        if d.join(".git").exists() {
            return None;
        }
        dir = d.parent();
        up.push_str("../");
    }
    None
}

/// The folder of the nearest `cairn.toml` at or above `start`, looking no higher than a
/// folder that holds a `.git`.
pub fn root_above(start: &Path) -> Option<PathBuf> {
    let start = std::fs::canonicalize(start).ok()?;
    let mut dir = if start.is_dir() {
        Some(start.as_path())
    } else {
        start.parent()
    };
    while let Some(d) = dir {
        if d.join("cairn.toml").is_file() {
            return Some(d.to_path_buf());
        }
        if d.join(".git").exists() {
            return None;
        }
        dir = d.parent();
    }
    None
}

/// `to`, as someone standing in `from` would write it. Both are absolute.
pub fn relative(from: &Path, to: &Path) -> String {
    let (a, b): (Vec<Component>, Vec<Component>) =
        (from.components().collect(), to.components().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    for _ in same..a.len() {
        out.push("..");
    }
    for part in &b[same..] {
        out.push(part);
    }
    out.to_string_lossy().replace('\\', "/")
}

/// Every `.crn` file under the `src` of the project in `root`.
pub fn sources_in(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(&root.join("src"), &mut Vec::new(), &mut out);
    out.into_iter().map(|(_, path)| path).collect()
}

/// Every `.crn` file under `dir`, with the folders between `dir` and it.
fn walk(dir: &Path, folders: &mut Vec<String>, out: &mut Vec<(Vec<String>, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.starts_with('.') {
            continue;
        }
        // A link isn't followed, as `cairn fmt` doesn't follow one: it could lead out of
        // the project, or round in a circle that names namespaces without end.
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            // A folder with a manifest of its own is another project.
            if path.join("cairn.toml").is_file() {
                continue;
            }
            folders.push(name);
            walk(&path, folders, out);
            folders.pop();
        } else if name.ends_with(".crn") {
            out.push((folders.clone(), path));
        }
    }
}

/// The project's migrations as they are now, to see whether they changed since it was read.
pub fn migrations_now(root: &Path) -> Vec<(String, String)> {
    migrations(root, root, "cairn.toml").unwrap_or_default()
}

/// The files of the project's `db` folder (decision 0113), each by its path from `cwd` and
/// its text. A migration that can't be read is an error: the tables would be others.
fn migrations(root: &Path, cwd: &Path, manifest: &str) -> Result<Vec<(String, String)>, Broken> {
    let link = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink());
    let folder = root.join(cairn_compiler::migrations::FOLDER);
    if link(&folder) {
        return Err(Broken::new(
            manifest,
            format!("{manifest}: `db` is a link, and a project's files have to be inside its own folder"),
        ));
    }
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return Ok(Vec::new());
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    paths.sort();
    let mut out = Vec::new();
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if name.starts_with('.') || !cairn_compiler::migrations::is_sql(&name) {
            continue;
        }
        let shown = relative(cwd, &path);
        if link(&path) {
            return Err(Broken::new(
                &shown,
                format!(
                    "{shown} is a link, and a project's files have to be inside its own folder"
                ),
            ));
        }
        let text = inside::read(root, &path)
            .map_err(|e| Broken::new(&shown, format!("can't read {shown}: {e}")))?;
        out.push((shown, text));
    }
    Ok(out)
}

/// The database that the migrations of the project whose `cairn.toml` is in `root` make. Only
/// that file and the migrations are read, and never the database.
pub fn database_of(root: &Path) -> Result<cairn_compiler::migrations::Database, String> {
    let cwd = here(root);
    let toml = root.join("cairn.toml");
    let shown = relative(&cwd, &toml);
    let text = inside::read(root, &toml).map_err(|e| format!("can't read {shown}: {e}"))?;
    let m = read_manifest(&text, &shown)?;
    if m.database.is_none() {
        return Err(format!("{shown} has no `[database]`"));
    }
    Ok(cairn_compiler::migrations::database(migrations(
        root, &cwd, &shown,
    )?)?)
}

/// What Node is given to do `cairn db` for the project whose `cairn.toml` is in `root`. Of its
/// files, only that and its migrations are read, but for `plans`: its programs may be half
/// written.
pub fn database_script(
    root: &Path,
    asked: &cairn_compiler::db_command::Asked,
) -> Result<String, String> {
    let cwd = here(root);
    let toml = root.join("cairn.toml");
    let shown = relative(&cwd, &toml);
    let manifest =
        inside::read(root, &toml).map_err(|e| format!("error: can't read {shown}: {e}\n"))?;
    let folder = crate::plain_path(root.to_path_buf());
    let project = cairn_compiler::db_command::Project {
        manifest: &manifest,
        shown: &shown,
        root: &folder.to_string_lossy(),
    };
    if asked.does == cairn_compiler::db_command::Does::Plans {
        let loaded = load(root)
            .map_err(|why| format!("error: {why}\n"))
            .and_then(|found| {
                crate::why::Loaded::of(&found).map_err(|why| format!("error: {why}\n"))
            })?;
        return cairn_compiler::db_command::plans(asked, &project, &loaded.db);
    }
    cairn_compiler::db_command::script(asked, &project, || migrations(root, &cwd, &shown))
}

/// What the folder `root` has of a project: its manifest, how a message shows that, and its
/// files in the order that numbers them.
fn read_folder(
    root: &Path,
    cwd: &Path,
) -> Result<(Manifest, String, Vec<cairn_compiler::manifest::Found>), Broken> {
    let toml = root.join("cairn.toml");
    let shown = relative(cwd, &toml);
    let text = inside::read(root, &toml)
        .map_err(|e| Broken::new(&shown, format!("can't read {shown}: {e}")))?;
    let m = read_manifest(&text, &shown)?;
    let mut found = Vec::new();
    for (top, test) in [("src", false), ("tests", true)] {
        // A project's files are inside its folder: a `src` that is a link to somewhere
        // else would let a tool kept to one folder read another.
        let linked =
            std::fs::symlink_metadata(root.join(top)).is_ok_and(|m| m.file_type().is_symlink());
        if linked {
            return Err(Broken::new(
                &shown,
                format!("{shown}: `{top}` is a link, and a project's files have to be inside its own folder"),
            ));
        }
        let mut files = Vec::new();
        walk(&root.join(top), &mut Vec::new(), &mut files);
        for (folders, path) in files {
            let parent = relative(cwd, path.parent().unwrap_or(root));
            found.push(cairn_compiler::manifest::Found {
                folders,
                path: relative(cwd, &path),
                folder: parent,
                test,
            });
        }
    }
    Ok((m, shown, found))
}

/// The program that packages are read for: its folder, which has those that were fetched, and
/// its lock, which says what each of them is (decision 0147).
struct Program<'a> {
    root: &'a Path,
    lock: Option<Lock>,
    /// The folders that were held to the lock already.
    held: RefCell<Vec<PathBuf>>,
}

/// The text of the `cairn.lock` beside a project's `cairn.toml`, if it has one.
pub fn lock_text(root: &Path) -> Result<Option<String>, Broken> {
    let path = root.join(lock::FILE);
    if std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(Broken::new(
            lock::FILE,
            "`cairn.lock` is a link, and a project's files have to be inside its own folder",
        ));
    }
    match inside::read(root, &path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Broken::new(
            lock::FILE,
            format!("can't read `cairn.lock`: {e}"),
        )),
    }
}

/// Every file of a package's folder, by its path from there, with its SHA-256. A link is
/// given as something that no package was published with.
pub fn files_in(folder: &Path) -> std::io::Result<Vec<(String, String)>> {
    fn walk(at: &Path, under: &str, out: &mut Vec<(String, String)>) -> std::io::Result<()> {
        for entry in std::fs::read_dir(at)? {
            let entry = entry?;
            let path = format!("{under}{}", entry.file_name().to_string_lossy());
            let kind = entry.file_type()?;
            if kind.is_dir() {
                walk(&entry.path(), &format!("{path}/"), out)?;
            } else if kind.is_file() {
                let bytes = std::fs::read(entry.path())?;
                out.push((path, lock::hex(&cairn_compiler::tools::sha256(&bytes))));
            } else {
                out.push((path, "not a file".into()));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(folder, "", &mut out)?;
    Ok(out)
}

/// The code of a package that was fetched, without the hashes of its files.
fn code_in(at: &Path) -> cairn_compiler::fetching::Folder {
    let text = |path: &Path| {
        let bytes = inside::read_bytes(at, path).unwrap_or_default();
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let sources = sources_in(at).into_iter();
    cairn_compiler::fetching::Folder {
        manifest: text(&at.join("cairn.toml")),
        files: Vec::new(),
        sources: sources.map(|p| (relative(at, &p), text(&p))).collect(),
    }
}

/// The folder of a package that was fetched for the program in `root`, if it is there and no
/// link leads to it.
pub fn fetched(root: &Path, name: &str, version: lock::Version) -> Option<PathBuf> {
    let at = root.join(lock::folder(name, version));
    let real = std::fs::canonicalize(&at).ok()?;
    (real == at && at.is_dir()).then_some(at)
}

impl Program<'_> {
    /// Where the packages that `m` names under `[dependencies]` are, for the folder `own`
    /// whose `cairn.toml` it is.
    fn folders_of(&self, m: &Manifest, own: &Path, shown: &str) -> Result<Vec<Used>, Broken> {
        let ours = self.root.join(lock::FOLDER);
        let from_registry = own.starts_with(&ours);
        let folder = |d: &cairn_compiler::packages::Dependency| {
            let locked = match lock::leads(d, self.lock.as_ref(), shown, from_registry)? {
                Leads::Path(path) => {
                    let at = std::fs::canonicalize(own.join(path)).ok();
                    let at = at.filter(|at| at.join("cairn.toml").is_file());
                    let at = at.map(|at| at.to_string_lossy().into_owned());
                    return cairn_compiler::packages::leads(d, at, &own.to_string_lossy(), shown);
                }
                Leads::Fetched(locked) => locked,
            };
            let at = fetched(self.root, &locked.name, locked.version);
            let at = at.ok_or_else(|| lock::not_here(locked))?;
            if !self.held.borrow().contains(&at) {
                let files = files_in(&at).map_err(|e| {
                    Broken::new(
                        lock::FILE,
                        format!(
                            "can't read {}: {e}",
                            lock::folder(&locked.name, locked.version)
                        ),
                    )
                })?;
                lock::holds(locked, &files)?;
                self.held.borrow_mut().push(at.clone());
            }
            Ok(Used {
                line: d.clone(),
                folder: at.to_string_lossy().into_owned(),
            })
        };
        m.dependencies.iter().map(folder).collect()
    }
}

/// The folders of the packages that the project in `root` names, and that those name. `false`
/// where a `cairn.toml` on the way can't be read, so there may be others.
pub fn package_folders(root: &Path) -> (Vec<PathBuf>, bool) {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut known = true;
    let mut next = vec![root.to_path_buf()];
    while let Some(at) = next.pop() {
        let toml = inside::read(&at, &at.join("cairn.toml")).ok();
        let Some(m) = toml.and_then(|t| read_manifest(&t, "cairn.toml").ok()) else {
            known = false;
            continue;
        };
        for d in m.dependencies.iter().filter(|d| d.version.is_none()) {
            let to = std::fs::canonicalize(at.join(&d.path)).ok();
            let to = to.filter(|to| to != root && !out.contains(to));
            if let Some(to) = to.filter(|to| to.join("cairn.toml").is_file()) {
                out.push(to.clone());
                next.push(to);
            }
        }
    }
    (out, known)
}

/// The packages that a project uses, and that they use: each folder read once.
fn packages_of(
    program: &Program,
    uses: &[Used],
    cwd: &Path,
) -> Result<Vec<cairn_compiler::packages::Read>, Broken> {
    let mut out: Vec<cairn_compiler::packages::Read> = Vec::new();
    let mut next: Vec<String> = uses.iter().rev().map(|u| u.folder.clone()).collect();
    while let Some(folder) = next.pop() {
        if out.iter().any(|p| p.folder == folder) {
            continue;
        }
        let at = Path::new(&folder);
        let (manifest, shown, files) = read_folder(at, cwd)?;
        let uses = program.folders_of(&manifest, at, &shown)?;
        next.extend(uses.iter().rev().map(|u| u.folder.clone()));
        out.push(cairn_compiler::packages::Read {
            folder,
            shown,
            manifest,
            files,
            uses,
        });
    }
    Ok(out)
}

/// The project whose `cairn.toml` is in `root`: its manifest, and its files in the order
/// that numbers them, its packages' after its own.
pub fn load(root: &Path) -> Result<Found, Broken> {
    load_with(root, false)
}

/// The project as another that uses it as a package sees it (decision 0148): its own files are a
/// package's, and the program is one that does nothing.
pub fn load_as_used(root: &Path) -> Result<Found, Broken> {
    load_with(root, true)
}

fn load_with(root: &Path, as_used: bool) -> Result<Found, Broken> {
    let root = std::fs::canonicalize(root).map_err(|e| {
        let shown = root.display().to_string();
        Broken::new(&shown, format!("can't read {shown}: {e}"))
    })?;
    let cwd = here(&root);
    let (mut m, shown, mut found) = read_folder(&root, &cwd)?;
    // A project without packages has no lock, or one that says nothing of it.
    let lock = match m.dependencies.is_empty() {
        true => None,
        false => lock_text(&root)?,
    };
    let read = |text: String| {
        Lock::read(&text).map_err(|why| Broken::new(lock::FILE, format!("cairn.lock: {why}")))
    };
    let program = Program {
        root: &root,
        lock: lock.map(read).transpose()?,
        held: RefCell::default(),
    };
    let uses = match as_used {
        false => program.folders_of(&m, &root, &shown)?,
        true => {
            m = cairn_compiler::publishing::user_of(&m);
            found.clear();
            vec![Used {
                line: m.dependencies[0].clone(),
                folder: root.to_string_lossy().into_owned(),
            }]
        }
    };
    let packages = packages_of(&program, &uses, &cwd)?;
    if let Some(lock) = &program.lock {
        let ours = root.join(lock::FOLDER);
        let fetched = packages
            .iter()
            .filter(|p| Path::new(&p.folder).starts_with(&ours));
        let fetched: Vec<_> = fetched
            .map(|p| (p.manifest.name.clone(), code_in(Path::new(&p.folder))))
            .collect();
        let held = cairn_compiler::fetching::as_its_code_says(lock, &fetched);
        held.map_err(|why| Broken::new(lock::FILE, why))?;
    }
    let lock = program.lock;
    let layout = cairn_compiler::manifest::layout(&m, found, &shown)?;
    let layout =
        cairn_compiler::manifest::with_database(layout, &m, || migrations(&root, &cwd, &shown))?;
    let folders = packages.iter().map(|p| PathBuf::from(&p.folder)).collect();
    let layout = cairn_compiler::packages::join(layout, &uses, &shown, packages)?;
    Ok(Found {
        root,
        layout,
        packages: folders,
        lock,
        name: m.name,
        run_grant: m.run_grant,
        test_grant: m.test_grant,
        run_secrets: m.run_secrets,
        models: m.models,
        database: m.database,
        modules: m.modules,
    })
}

/// One of a project's packages, as a list for people and agents has it (decision 0147): which
/// one it is, what its lines in `cairn.toml` let it do, and what its code asks for, which the
/// lock has.
pub struct InUse {
    pub name: String,
    /// The version of one from the registry; the folder, as the line has it, of any other.
    pub version: Option<String>,
    pub folder: String,
    /// Whether the project's own `cairn.toml` names it.
    pub direct: bool,
    pub uses: Vec<String>,
    pub modules: Vec<String>,
    pub asks: Vec<String>,
}

pub fn in_use(found: &Found) -> Vec<InUse> {
    let each = found.layout.packages.iter().zip(&found.packages);
    let ours = found.root.join(lock::FOLDER);
    let mut all: Vec<InUse> = each
        .map(|(p, at)| {
            let locked = found.lock.as_ref().and_then(|l| l.get(&p.name));
            let locked = locked.filter(|_| at.starts_with(&ours));
            // The program's own line is what holds it. Without one, those of the packages that
            // use it add up, and each of those is held to a line itself.
            let direct = p.line_of(0).is_some();
            let of = |list: &dyn Fn(&cairn_compiler::project::Need) -> &Vec<String>| {
                let mut all: Vec<String> = Vec::new();
                let lines = p.needed_by.iter().filter(|n| !direct || n.by == 0);
                for one in lines.flat_map(list) {
                    if !all.contains(one) {
                        all.push(one.clone());
                    }
                }
                all
            };
            InUse {
                name: p.name.clone(),
                version: locked.map(|l| l.version.to_string()),
                folder: relative(&found.root, at),
                direct,
                uses: of(&|n| &n.uses),
                modules: of(&|n| &n.modules),
                asks: locked.map_or(Vec::new(), |l| l.uses.clone()),
            }
        })
        .collect();
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

impl InUse {
    pub fn to_json(&self) -> cairn_compiler::json::Value {
        use cairn_compiler::json::Value;
        let list = |all: &[String]| Value::Arr(all.iter().map(|a| a.as_str().into()).collect());
        let version = self.version.as_deref().map_or(Value::Null, Value::from);
        cairn_compiler::json::obj([
            ("name", self.name.as_str().into()),
            ("version", version),
            ("folder", self.folder.as_str().into()),
            ("direct", self.direct.into()),
            ("uses", list(&self.uses)),
            ("modules", list(&self.modules)),
            ("asks", list(&self.asks)),
        ])
    }
}

/// What the project's namespaces offer, as declarations without bodies (decision 0040):
/// `cairn check --emit interface` and the `interface` tool of `cairn mcp`. `under` is
/// the files and folders asked about, or none for the whole project; `read` gives a
/// member's text. The entry file and the files under `tests/` offer nothing. A file
/// that can't be read or parsed is left out, and named.
pub fn interface_text(
    found: &Found,
    under: &[PathBuf],
    public_only: bool,
    server_text: bool,
    read: &dyn Fn(&str) -> Option<String>,
) -> Result<String, String> {
    interface_of(found, 0, under, public_only, server_text, read)
}

/// The same for what package number `package` of the project's offers, or 0 for the project.
pub fn interface_of(
    found: &Found,
    package: usize,
    under: &[PathBuf],
    public_only: bool,
    server_text: bool,
    read: &dyn Fn(&str) -> Option<String>,
) -> Result<String, String> {
    let wanted: Vec<PathBuf> = under
        .iter()
        .map(|p| std::fs::canonicalize(p).map_err(|e| format!("can't read {}: {e}", p.display())))
        .collect::<Result<_, _>>()?;
    let mut spaces: std::collections::BTreeMap<&str, String> = Default::default();
    let mut any = false;
    let members = found.layout.members.iter();
    for m in members.filter(|m| m.package == package) {
        if m.role != Role::Source {
            continue;
        }
        let real = std::fs::canonicalize(&m.path).unwrap_or_else(|_| PathBuf::from(&m.path));
        if !wanted.is_empty() && !wanted.iter().any(|w| real.starts_with(w)) {
            continue;
        }
        any = true;
        let text = read(&m.path).ok_or_else(|| format!("can't read {}", m.path))?;
        let (file, diags) = cairn_compiler::syntax::parse_file(&text);
        if diags.iter().any(|d| d.is_error()) {
            return Err(format!("{} has syntax errors: fix them first", m.path));
        }
        let offered = cairn_compiler::syntax::outline::declarations(&file, public_only);
        // A file `cairn tools` generated has a server's descriptions for doc comments: text
        // from outside, which `cairn init --agent` keeps out of `AGENTS.md`, a file agents
        // read as instructions (decision 0093, the security audit's 4-16).
        let offered = if !server_text && cairn_compiler::tools::pins(&text).is_some() {
            let kept: Vec<&str> = offered
                .lines()
                .filter(|l| !l.trim_start().starts_with("///"))
                .collect();
            if kept.is_empty() {
                String::new()
            } else {
                format!(
                    "// {}: generated by `cairn tools`, its server's descriptions left out\n{}\n",
                    m.path.rsplit(['/', '\\']).next().unwrap_or(&m.path),
                    kept.join("\n")
                )
            }
        } else {
            offered
        };
        let space = spaces.entry(m.namespace.as_str()).or_default();
        if !offered.is_empty() {
            if !space.is_empty() {
                space.push('\n');
            }
            space.push_str(&offered);
        }
    }
    if !any {
        return Err(
            "nothing there offers an interface: it is what a namespace's files under `src/` offer other files, and the entry file and test files offer none"
                .into(),
        );
    }
    let mut out = String::new();
    for (namespace, text) in spaces {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!("namespace {namespace}\n\n"));
        out.push_str(if text.is_empty() {
            "// nothing other files can use\n"
        } else {
            &text
        });
    }
    Ok(out)
}

/// The project a file would belong to: the root of the nearest one above it, if the file
/// is under that project's `src/` or `tests/`, and the path the project knows the file
/// by. The project isn't read: `load` does that.
pub fn root_of(file: &Path) -> Option<(PathBuf, String)> {
    let root = root_above(file)?;
    let real = std::fs::canonicalize(file).ok()?;
    let inside = ["src", "tests"]
        .iter()
        .any(|top| real.starts_with(root.join(top)));
    if !inside {
        return None;
    }
    let cwd = here(&root);
    Some((root, relative(&cwd, &real)))
}

/// The project a file belongs to: the nearest one above it, if the file is under that
/// project's `src/` or `tests/`. Any other file is a program of one file.
pub fn of_file(file: &Path) -> Result<Option<(Found, String)>, Broken> {
    let Some((root, path)) = root_of(file) else {
        return Ok(None);
    };
    let found = load(&root)?;
    Ok(found.layout.index(&path).is_some().then_some((found, path)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cairn_compiler::manifest::{manifest, Manifest};

    /// Each project of the repository, built: what a function comes to is what the checker
    /// followed, across its files too, and what it reaches is what it declares.
    #[test]
    fn what_a_project_does_is_what_its_files_say() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let (mut built, mut wrong) = (0, Vec::new());
        for of in ["examples", "tests/corpus/projects", "apps", "tests/traces"] {
            let folders = match std::fs::read_dir(repo.join(of)) {
                Ok(folders) => folders,
                // The film recommender, which `scripts/fetch-films.sh` brings, as CI does.
                Err(_) if of == "apps" && std::env::var_os("CI").is_none() => continue,
                Err(why) => panic!("{of}: {why}"),
            };
            for folder in folders {
                let root = folder.unwrap().path();
                let Ok(found) = load(&root) else {
                    continue;
                };
                let members = &found.layout.members;
                let mut db = cairn_compiler::db::Database::new();
                db.set_project(found.layout.clone());
                for m in members {
                    db.set_file(&m.path, found.read(&m.path).unwrap());
                }
                let Some(c) = members.first().and_then(|m| db.unfollowed(&m.path)) else {
                    continue;
                };
                built += 1;
                let all = c.missed.iter().chain(&c.undeclared);
                wrong.extend(all.map(|w| format!("{}: {w}", root.display())));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        assert!(built > 15, "only {built} projects were built");
    }

    #[test]
    fn a_manifest_gives_a_name_and_a_namespace() {
        let m = manifest("[package]\nname = \"acme-support\"  # the package\nversion = \"0.3.0\"\n\n[run]\ngrant = []\n").unwrap();
        assert_eq!(
            m,
            Manifest {
                name: "acme-support".into(),
                version: Some("0.3.0".into()),
                namespace: None,
                ..Manifest::default()
            }
        );
        let m = manifest("[package]\nname = \"acme-support\"\nnamespace = \"Acme\"\n").unwrap();
        assert_eq!(m.namespace.as_deref(), Some("Acme"));
        assert!(manifest("[package]\nversion = \"1.0.0\"\n")
            .unwrap_err()
            .contains("no `name`"));
        assert!(manifest("[package]\nname = acme\n")
            .unwrap_err()
            .contains("double quotes"));
        assert!(manifest("[package]\nname = \"9lives\"\n")
            .unwrap_err()
            .contains("gives no namespace"));
        // A root namespace named after a standard module would take its place.
        for name in ["math", "console", "std", "option"] {
            assert!(manifest(&format!("[package]\nname = \"{name}\"\n"))
                .unwrap_err()
                .contains("the name of the standard"));
        }
        assert!(
            manifest("[package]\nname = \"x\"\nnamespace = \"Assert.Tools\"\n")
                .unwrap_err()
                .contains("`Assert`")
        );
        assert!(
            manifest("[package]\nname = \"a\"\nnamespace = \"Acme.9\"\n")
                .unwrap_err()
                .contains("isn't a namespace")
        );
    }

    #[test]
    fn a_project_is_found_from_any_file_in_it() {
        let base = std::env::temp_dir().join(format!("cairn-project-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let write = |rel: &str, text: &str| {
            let path = base.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(".git/HEAD", "");
        write(
            "app/cairn.toml",
            "[package]\nname = \"acme-support\"\nnamespace = \"Acme\"\n",
        );
        write("app/src/main.crn", "Console.Print(1);\n");
        write("app/src/money.crn", "");
        write("app/src/order_lines/total.crn", "");
        write("app/tests/order_lines/total.crn", "");
        write("app/scripts/once.crn", "");
        write(
            "app/src/vendored/cairn.toml",
            "[package]\nname = \"other\"\n",
        );
        write("app/src/vendored/src/x.crn", "");
        write("loose.crn", "");

        let found = load(&base.join("app")).unwrap();
        let seen: Vec<(String, &str, Role)> = found
            .layout
            .members
            .iter()
            .map(|m| {
                let rel = m.path.rsplit("app/").next().unwrap().to_string();
                (rel, m.namespace.as_str(), m.role)
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("src/main.crn".to_string(), "Acme", Role::Entry),
                ("src/money.crn".to_string(), "Acme", Role::Source),
                (
                    "src/order_lines/total.crn".to_string(),
                    "Acme.OrderLines",
                    Role::Source
                ),
                (
                    "tests/order_lines/total.crn".to_string(),
                    "Acme.OrderLines",
                    Role::Test
                ),
            ]
        );
        // A file under `src/` or `tests/` belongs to the project; any other is on its own.
        assert!(of_file(&base.join("app/src/order_lines/total.crn"))
            .unwrap()
            .is_some());
        assert!(of_file(&base.join("app/tests/order_lines/total.crn"))
            .unwrap()
            .is_some());
        assert!(of_file(&base.join("app/scripts/once.crn"))
            .unwrap()
            .is_none());
        // Nothing is looked for above a folder that holds a `.git`.
        assert!(of_file(&base.join("loose.crn")).unwrap().is_none());
        // A folder with its own manifest is its own project.
        let inner = of_file(&base.join("app/src/vendored/src/x.crn"))
            .unwrap()
            .unwrap();
        assert_eq!(inner.0.layout.members.len(), 1);
        assert_eq!(inner.0.layout.members[0].namespace, "Other");

        // Two folders that give one namespace.
        write("app/src/order-lines/more.crn", "");
        let why = load(&base.join("app")).unwrap_err().to_string();
        assert!(
            why.contains("both give the namespace `Acme.OrderLines`"),
            "{why}"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
