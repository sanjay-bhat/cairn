// A stand-in for the tracker's server (decision 0093): a function for each tool, named as
// its method is, taking the arguments and giving the answer, each as JSON text. What it
// throws is the tool's failure; `CairnBudgetExceeded` is a spent budget, as a runner says it.
const issues = [
  { id: 1, title: "Crash on start", labels: [], open: true },
  { id: 2, title: "Typo in the docs", labels: ["docs"], open: true, assignee: "sam" },
  // A property the schema doesn't list is passed over, as JSON Schema allows.
  { id: 3, title: "crash when saving", labels: ["bug"], open: true, reported: "2026-12-01" },
];

export async function SearchIssues(args) {
  const a = JSON.parse(args);
  const labelled = (i) => (a.labels ?? []).every((l) => i.labels.includes(l));
  const found = issues.filter(labelled).slice(0, a.per_page ?? 30);
  return JSON.stringify({ issues: found, total: found.length });
}

export async function AddLabel(args) {
  const a = JSON.parse(args);
  // An answer that isn't what the tool promised: a string.
  if (a.id === 7) return JSON.stringify({ labelled: true });
  issues.find((i) => i.id === a.id).labels.push(a.label);
  return JSON.stringify(`labelled #${a.id} ${a.label}`);
}

export async function CloseIssue(args) {
  const a = JSON.parse(args);
  if (a.id === 404) throw new Error("there is no issue #404");
  if (a.id === 99) {
    const spent = new Error(JSON.stringify({ capability: "Tracker.CloseIssue", limit: 2 }));
    spent.name = "CairnBudgetExceeded";
    throw spent;
  }
  return JSON.stringify(`closed #${a.id} with ${JSON.stringify(a)}`);
}

export async function Stats(args) {
  return JSON.stringify({ bug: 1, docs: 1 });
}
