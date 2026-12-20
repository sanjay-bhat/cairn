// `cairn-lang/codemode` (decision 0093): code mode's runner. A model writes a small Cairn
// program that calls tools; the runner checks it, refuses it before any of it runs if it
// reaches past its grant, and runs it in a worker under a budget.

import type { Diagnostic } from "./compiler.mjs";

/** Makes one tool call: the tool's name as the server has it, and its arguments as JSON text; resolves to its answer as JSON text, or rejects with the tool's failure. */
export type ToolCall = (tool: string, argumentsJson: string) => Promise<string>;

export interface Server {
  /** The file `cairn tools` (or `declareTools`) generated from the server's tool list. */
  declarations: string;
  call: ToolCall;
  /** The server's tool list now, as `tools/list` gives it: a reached tool whose pinned definition differs is refused. */
  live?: unknown;
}

/** A tool a program can call, and where. */
export interface Reached {
  server: string;
  tool: string;
  /** `Tracker.SearchIssues`. */
  capability: string;
  calls: { line: number; inLoop: boolean }[];
  /** What the server says of the tool: its word, deciding nothing. */
  said: string | null;
}

export interface Checked {
  ok: boolean;
  errors: Diagnostic[];
  warnings: Diagnostic[];
  reach: Reached[];
  /** The line of each `extern` the program declares, which a run refuses. */
  externs: number[];
}

export interface Budget {
  /** The program's own steps: function and lambda entries, and loop turns. */
  steps?: number;
  /** Calls allowed for a capability, a tool's (`Tracker.AddLabel`), a server's (`Tracker`) or `Tool`. */
  calls?: Record<string, number>;
  ms?: number;
  memoryMb?: number;
  /** Characters of output. */
  output?: number;
}

export interface RunOptions {
  /** Capabilities granted: tools only, as `Tracker.SearchIssues`, `Tracker` or `Tool`. */
  grant?: string[];
  budget?: Budget;
  /** In the host's own thread: steps, calls and output are limited, time and memory aren't. */
  inline?: boolean;
}

export interface Refusal {
  reason: "not granted" | "extern" | "tool changed" | "tool gone" | "host";
  message: string;
  capability?: string;
  tool?: string;
  server?: string;
  line?: number;
  lines?: number[];
}

export interface RunResult {
  outcome: "errors" | "refused" | "finished" | "panicked" | "ended" | "budget";
  /** What it printed, up to the budget's `output`. */
  output: string;
  /** Steps taken; `null` where the host ended the worker. */
  steps: number | null;
  /** Calls made, by tool capability. */
  calls: Record<string, number>;
  reach: Reached[];
  errors?: Diagnostic[];
  warnings?: Diagnostic[];
  refused?: Refusal[];
  panic?: { message: string; frames: string[]; line?: number | null };
  /** A `?` in its statements met an `Err` or a `None` (decision 0094). */
  ended?: { value: string; line: number | null };
  budget?: { limit: "steps" | "time" | "memory" | "output"; max: number; line?: number | null };
  /** Said of an inline run: what it couldn't limit. */
  inline?: string;
}

export interface Runner {
  /** What a model is shown: each tool's signature and doc comments. */
  readonly signatures: string;
  check(code: string): Promise<Checked>;
  run(code: string, options?: RunOptions): Promise<RunResult>;
}

export declare const DEFAULT_BUDGET: Readonly<Required<Omit<Budget, "calls">>>;
export declare function createRunner(options: { tools: Record<string, Server> }): Promise<Runner>;
export declare function declareTools(server: string, list: unknown): Promise<string>;
export declare function fromMcp(client: { callTool(request: { name: string; arguments: unknown }): Promise<unknown> }): ToolCall;
export declare function fromFunctions(functions: Record<string, (args: any) => unknown>): ToolCall;
