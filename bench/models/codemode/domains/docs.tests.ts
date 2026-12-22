// ---- stand-in tools for the hidden tests: they hold files and pages, note every call, and can fail.

class FakeFiles implements Files {
  // The files, private: a test reads a copy, so an answer can write one only through the tool.
  #texts: Map<string, string>;
  get texts(): Map<string, string> {
    return new Map(this.#texts);
  }
  unreadable: string[] = [];
  #calls: string[] = [];
  get calls(): string[] {
    return [...this.#calls];
  }
  readOnly = false;

  constructor(texts: [string, string][]) {
    this.#texts = new Map(texts);
  }

  async paths(folder: string): Promise<Result<string[], DocError>> {
    this.#calls.push(`paths ${folder}`);
    const found = [...this.#texts.keys()].filter((p) => p.startsWith(`${folder}/`));
    return found.length ? ok(found) : err({ kind: "missing", path: folder });
  }

  async read(path: string): Promise<Result<string, DocError>> {
    this.#calls.push(`read ${path}`);
    if (this.unreadable.includes(path)) return err({ kind: "unreadable", path });
    const text = this.#texts.get(path);
    return text === undefined ? err({ kind: "missing", path }) : ok(text);
  }

  async write(path: string, text: string): Promise<Result<boolean, DocError>> {
    this.#calls.push(`write ${path}`);
    if (this.readOnly) return err({ kind: "denied", path });
    this.#texts.set(path, text);
    return ok(true);
  }

  /** The calls that wrote a file. */
  writes(): string[] {
    return this.calls.filter((c) => c.startsWith("write "));
  }

  // Last, so every field is there first: nothing can be added to a stand-in afterwards.
  #sealed = Object.preventExtensions(this);
}

class FakeWeb implements Web {
  // Private: an answer reaches the data only through the tools (review of 21 December 2026).
  #pages: Map<string, string>;
  #fetched: string[] = [];
  get fetched(): string[] {
    return [...this.#fetched];
  }

  constructor(pages: [string, string][]) {
    this.#pages = new Map(pages);
  }

  async fetch(url: string): Promise<Result<string, DocError>> {
    this.#fetched.push(url);
    const text = this.#pages.get(url);
    return text === undefined ? err({ kind: "unreachable", url }) : ok(text);
  }

  // Last, so every field is there first: nothing can be added to a stand-in afterwards.
  #sealed = Object.preventExtensions(this);
}

// Their logs are private, their prototypes frozen and their objects closed, so an answer can't
// wipe or replace what a test reads (reviews of 20 and 21 December 2026: `(tracker as any).calls
// = []` passed, and so did an own `writes` given by `Object.defineProperties`).
Object.freeze(FakeFiles.prototype);
Object.freeze(FakeWeb.prototype);
