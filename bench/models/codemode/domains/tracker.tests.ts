// ---- stand-in tools for the hidden tests: they hold issues, note every call, and can fail.

class FakeTracker implements Tracker {
  #calls: string[] = [];
  get calls(): string[] {
    return [...this.#calls];
  }
  down = false;
  // Private: an answer reaches the data only through the tools (review of 21 December 2026).
  #issues: Issue[];

  constructor(issues: Issue[]) {
    this.#issues = issues;
  }

  async search(state: string): Promise<Result<Issue[], ToolError>> {
    this.#calls.push(`search ${state}`);
    if (this.down) return err({ kind: "refused", why: "the tracker is down" });
    return ok(this.#issues.filter((i) => state === "all" || (state === "open" && i.open) || (state === "closed" && !i.open)));
  }

  async get(id: number): Promise<Result<Issue, ToolError>> {
    this.#calls.push(`get ${id}`);
    if (this.down) return err({ kind: "refused", why: "the tracker is down" });
    const found = this.#issues.find((i) => i.id === id);
    return found ? ok(found) : err({ kind: "notFound", id });
  }

  async label(id: number, label: string): Promise<Result<boolean, ToolError>> {
    this.#calls.push(`label ${id} ${label}`);
    const k = this.#issues.findIndex((i) => i.id === id);
    if (k < 0) return err({ kind: "notFound", id });
    if (this.#issues[k].labels.includes(label)) return ok(false);
    this.#issues[k] = { ...this.#issues[k], labels: [...this.#issues[k].labels, label] };
    return ok(true);
  }

  async close(id: number, comment: string): Promise<Result<boolean, ToolError>> {
    this.#calls.push(`close ${id} ${comment}`);
    const k = this.#issues.findIndex((i) => i.id === id);
    if (k < 0) return err({ kind: "notFound", id });
    if (!this.#issues[k].open) return ok(false);
    this.#issues[k] = { ...this.#issues[k], open: false };
    return ok(true);
  }

  /** The calls that changed the tracker. */
  writes(): string[] {
    return this.calls.filter((c) => c.startsWith("label ") || c.startsWith("close "));
  }

  // Last, so every field is there first: nothing can be added to a stand-in afterwards.
  #sealed = Object.preventExtensions(this);
}

class FakeChat implements Chat {
  #posts: string[] = [];
  get posts(): string[] {
    return [...this.#posts];
  }

  async post(message: string): Promise<Result<boolean, ToolError>> {
    this.#posts.push(message);
    return ok(true);
  }

  // Last, so every field is there first: nothing can be added to a stand-in afterwards.
  #sealed = Object.preventExtensions(this);
}

function fakeIssue(id: number, title: string, labels: string[], open: boolean): Issue {
  return { id, title, body: "", labels, open };
}

// Their logs are private, their prototypes frozen and their objects closed, so an answer can't
// wipe or replace what a test reads (reviews of 20 and 21 December 2026: `(tracker as any).calls
// = []` passed, and so did an own `writes` given by `Object.defineProperties`).
Object.freeze(FakeTracker.prototype);
Object.freeze(FakeChat.prototype);
