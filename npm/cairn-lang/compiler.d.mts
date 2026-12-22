// `cairn-lang/compiler`: the Cairn compiler as WebAssembly, in a page or in Node. What these
// types name is the stable part. The object also carries the `cairn` command's own requests,
// which aren't typed here: they may change from one version to the next.

/** The compiler stopped: a bug of its own, or no stack left. It has been restarted. */
export declare class CompilerCrash extends Error {
  /** `said`: what the compiler's panic said, with its place. */
  constructor(cause: unknown, said?: string);
  readonly cause: unknown;
}

export interface Place {
  /** Offsets in the text, in UTF-8 bytes. */
  start: number;
  end: number;
  /** Lines and columns, from 1. */
  line: number;
  column: number;
  endLine: number;
  endColumn: number;
}

export interface Fix {
  message: string;
  /** A fix the compiler is certain of, which `cairn fix` would apply. */
  certain: boolean;
  edits: { span: Place; replacement: string }[];
}

export interface Diagnostic {
  /** `C0201` and the rest: docs/errors.md says what each means. */
  code: string;
  severity: "error" | "warning";
  message: string;
  file: string;
  span: Place;
  label?: string;
  notes: string[];
  fixes: Fix[];
}

export interface Report {
  errors: number;
  warnings: number;
  /** What `cairn check` would print. */
  text: string;
  diagnostics: Diagnostic[];
  /** Whether a program was compiled: `build` with no errors. */
  built: boolean;
}

export interface Built extends Report {
  /** Whether the program has statements to run, or `Main`. */
  runs?: boolean;
  bytes?: number;
  /** The compiled module, where `built` is true. */
  wasm?: Uint8Array;
}

export interface Formatted {
  /** The formatted text where `ok`; what stopped it otherwise. */
  ok: boolean;
  text: string;
}

export interface Compiler {
  /** The compiler's version, as `cairn --version` says it. */
  readonly version: string;
  /** The JavaScript a compiled program runs with, which `cairn build` writes as `.mjs`. */
  readonly loader: string;
  /** What `cairn check` reports of one file. */
  check(source: string, name?: string): Promise<Report>;
  /** The same, and the compiled program where there are no errors. */
  build(source: string, name?: string): Promise<Built>;
  /** `cairn fmt` of one file. */
  format(source: string, name?: string): Promise<Formatted>;
}

/**
 * Loads the compiler: from `compiler.wasm` beside this module by default (a `file:` URL in
 * Node, fetched in a page), or from a URL, or from its bytes.
 */
export declare function loadCompiler(source?: URL | string | BufferSource | WebAssembly.Module): Promise<Compiler>;
