//! What a run holds each package to (decision 0146).
//!
//! The checker holds a package to the capabilities its line in `cairn.toml` allows
//! (`check/allowed.rs`). A line can also name what it allows one for, as a grant does:
//! `Net(api.stripe.com)`. Which host a program asks for is known only when it runs, so the run
//! has to know who is asking.
//!
//! It is settled here, once, when every body is made. Each instruction knows the line of the
//! source it came from. Where a package's own code calls into the library, or makes a value of
//! one of its functions, it gets a copy of that function, and that a copy of what it calls, down
//! to the host's functions, which are imported again under a name with the package's limit in
//! it. The loader hands each of those over held to that limit. So nothing about who is asking is
//! kept while the program runs, and there is no moment at which it could be wrong.
//!
//! A package whose line names nothing (`Net`) needs no copies: it may do what the run may. A
//! program without packages is untouched.

use super::{Body, FuncKey, Gen, NO_PLACE};
use crate::check::allowed::Allowed;
use crate::check::std_ns;
use crate::diag::Span;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use wasm_encoder::Instruction;

/// The section that says what each limit is: its number, the package it is the limit of, and one
/// thing that the package may do. `1 stripe Net(api.stripe.com)`, a line for each.
pub const LIMITS: &str = "cairn.limits";

/// What a run that isn't granted enough is told of each package that is held to a name: what
/// is enough for it is often narrower than what the program asks for. With each, the
/// capabilities it is about.
pub fn enough(wasm: &[u8]) -> Vec<(Vec<String>, String)> {
    let mut of: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for line in super::section_lines(wasm, LIMITS) {
        if let [_, package, may] = line.splitn(3, ' ').collect::<Vec<_>>()[..] {
            of.entry(package.into()).or_default().push(may.into());
        }
    }
    let each = of.into_iter().map(|(package, may)| {
        let named = may.iter().filter_map(|m| m.split_once('('));
        let about = named.map(|(c, _)| c.split('.').next().unwrap_or(c).to_string());
        let all = may.join(",");
        let said = format!("help: the package `{package}` can do no more than its line in `cairn.toml` says, whatever this run grants. `--grant \"{all}\"` is enough for it\n");
        (about.collect(), said)
    });
    each.collect()
}

/// The capabilities a grant names something for, and the loader's modules that ask.
const NAMED: &[&str] = &["Net", "Env", "Llm", "Fs"];
const HELD: &[&str] = &["cairn:http", "cairn:env", "cairn:llm", "cairn:files"];

/// Another function that this one calls, or makes a value of.
fn target(ins: &Instruction) -> Option<u32> {
    match ins {
        Instruction::Call(id) | Instruction::ReturnCall(id) | Instruction::RefFunc(id) => Some(*id),
        _ => None,
    }
}

fn aim(ins: &mut Instruction, to: u32) {
    if let Instruction::Call(id) | Instruction::ReturnCall(id) | Instruction::RefFunc(id) = ins {
        *id = to;
    }
}

/// A call in a function: the place of its instruction, what it calls, and the limit that the
/// code calling is under.
type Asked = (usize, u32, Option<usize>);

impl Gen<'_> {
    /// Gives each package that is held to a name its own way to the host.
    pub(super) fn hold_packages(&mut self) {
        let limits = self.limits();
        if limits.iter().all(|l| *l == 0) {
            return;
        }
        // Where the program's own code is, or a package's: the limit it is under. `None` for
        // the library's, and for what no line of the source is behind.
        let names = self.names;
        let under = |at: u32| {
            let span = Span::at(at);
            let ours = at != NO_PLACE && !std_ns::is_std(span);
            ours.then(|| names.map_or(0, |n| limits[n.package(span)]))
        };
        // Each function's calls, with the limit that the code calling is under, if it is
        // anybody's.
        let calls = |body: &Body| -> Vec<Asked> {
            let mut marks = body.marks.iter().peekable();
            // Before its first line, a function is of whoever wrote that.
            let mut whose = body.marks.iter().find_map(|m| under(m.1));
            let mut out = Vec::new();
            for (i, ins) in body.code.iter().enumerate() {
                while let Some(m) = marks.next_if(|m| m.0 as usize <= i) {
                    whose = under(m.1).or(whose);
                }
                out.extend(target(ins).map(|id| (i, id, whose)));
            }
            out
        };
        let mut every: Vec<(FuncKey, Vec<Asked>)> =
            self.bodies.iter().map(|(k, b)| (*k, calls(b))).collect();
        every.sort_by_key(|(k, _)| self.func_ids[k]);

        // The library's functions by which the host is reached for something a grant names:
        // from its imports, up through whoever calls them.
        let mut callers: HashMap<u32, Vec<u32>> = HashMap::new();
        for (key, calls) in &every {
            for (_, to, whose) in calls {
                if whose.is_none() {
                    let from = self.func_ids[key];
                    callers.entry(*to).or_default().push(from);
                }
            }
        }
        let asks = |k: &FuncKey| match k {
            FuncKey::Extern(x) => {
                let module = self.externs[*x as usize].binds.module.as_deref();
                module.is_some_and(|m| HELD.contains(&m))
            }
            _ => false,
        };
        let mut next: Vec<u32> = (0u32..)
            .zip(&self.func_keys)
            .filter(|(_, k)| asks(k))
            .map(|(id, _)| id)
            .collect();
        let mut reaches: HashSet<u32> = HashSet::new();
        while let Some(id) = next.pop() {
            if reaches.insert(id) {
                next.extend(callers.get(&id).into_iter().flatten());
            }
        }

        // From each call that code under a limit makes to one of those, a copy of it.
        let mut copies: BTreeMap<(usize, u32), u32> = BTreeMap::new();
        for (key, calls) in &every {
            for (i, to, whose) in calls {
                let limit = whose.unwrap_or(0);
                if limit == 0 || !reaches.contains(to) {
                    continue;
                }
                let copy = self.copy_under(limit, *to, &reaches, &mut copies);
                if let Some(body) = self.bodies.get_mut(key) {
                    aim(&mut body.code[*i], copy);
                }
            }
        }
        let used: BTreeSet<usize> = copies.keys().map(|(limit, _)| *limit).collect();
        self.limited = self.limit_lines(&used);
    }

    /// The number of the copy of function `id` that is under `limit`, made if there is none.
    fn copy_under(
        &mut self,
        limit: usize,
        id: u32,
        reaches: &HashSet<u32>,
        copies: &mut BTreeMap<(usize, u32), u32>,
    ) -> u32 {
        if let Some(&made) = copies.get(&(limit, id)) {
            return made;
        }
        let of = self.func_keys[id as usize];
        let key = match of {
            FuncKey::Extern(x) => {
                let mut held = self.externs[x as usize].clone();
                held.name = format!("{}#{limit}", held.name);
                held.limit = Some(limit);
                self.externs.push(held);
                FuncKey::Extern(self.externs.len() as u32 - 1)
            }
            _ => FuncKey::Copy(id, limit as u32),
        };
        let made = self.func(key);
        // Before its own calls are followed: a function may call itself.
        copies.insert((limit, id), made);
        if let Some(mut body) = self.bodies.get(&of).cloned() {
            for ins in &mut body.code {
                if let Some(to) = target(ins).filter(|to| reaches.contains(to)) {
                    aim(ins, self.copy_under(limit, to, reaches, copies));
                }
            }
            self.bodies.insert(key, body);
        }
        made
    }

    /// What `a` allows, by the capability of the language that the host asks about: a package's
    /// own `Stripe.Read(api.stripe.com)` is `Net(api.stripe.com)` to it.
    fn as_the_host_asks(&self, a: &Allowed) -> Allowed {
        let parent = self.syms.capabilities.parent(&a.capability);
        Allowed {
            capability: parent.unwrap_or(&a.capability).to_string(),
            named: a.named.clone(),
        }
    }

    /// The limit each package is under, by the package's number, which is the limit's own too: 0
    /// for the program, and for a package that may do all that the run may, of what it may do
    /// at all.
    fn limits(&self) -> Vec<usize> {
        let packages = self.names.map_or(0, |n| n.packages().len());
        let held = |package: &usize| {
            let allowed = self.syms.allowances.of(*package).iter();
            allowed.map(|a| self.as_the_host_asks(a)).any(|a| {
                let family = a.capability.split('.').next().unwrap_or("");
                a.named.is_some() && NAMED.contains(&family)
            })
        };
        (0..=packages)
            .map(|p| if p > 0 && held(&p) { p } else { 0 })
            .collect()
    }

    /// The lines of [`LIMITS`], for the packages whose limit something is under.
    fn limit_lines(&self, used: &BTreeSet<usize>) -> Vec<String> {
        let line = |package: usize, a: &Allowed| {
            let name = self.names.map_or("", |n| n.package_name(package));
            let a = self.as_the_host_asks(a);
            let named = a.named.map_or(String::new(), |n| format!("({n})"));
            format!("{package} {name} {}{named}", a.capability)
        };
        used.iter()
            .flat_map(|&p| self.syms.allowances.of(p).iter().map(move |a| line(p, a)))
            .collect()
    }
}
