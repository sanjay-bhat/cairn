// `cairn-lang/codemode` (decision 0093): code mode's runner. A model writes a small Cairn
// program that calls tools; the runner checks it, refuses it before any of it runs if it
// reaches past its grant, and runs it in a process of its own under a budget.

import type { Diagnostic } from "./compiler.mjs";

/** Makes one tool call: the tool's name as the server has it, and its arguments as JSON text; resolves to its answer as JSON text, or rejects with the tool's failure. */
export type ToolCall = (tool: string, argumentsJson: string) => Promise<string>;

export interface Server {
  /** The file `cairn tools` (or `declareTools`) generated from the server's tool list. */
  declarations: string;
  /** Makes the server's tool calls. A runner that only checks and replays needs none. */
  call?: ToolCall;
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
  /** Calls allowed for a capability, a tool's (`Tracker.AddLabel`), a server's (`Tracker`) or `Tool`, which is 10,000 unless given. */
  calls?: Record<string, number>;
  /** Characters of arguments its calls may send in all. */
  sent?: number;
  ms?: number;
  /** The most its objects may take, and its buffers (`Bytes`) besides: each is held to it. */
  memoryMb?: number;
  /** Characters of output. */
  output?: number;
}

/** A call that waits for a yes: what would be sent, and to whom. */
export interface Asked {
  server: string;
  tool: string;
  capability: string;
  /**
   * The arguments, as the JSON text that will be sent, every character in it that can't be seen or
   * that a terminal acts on written as its escape. The model wrote it: show it as text.
   */
  arguments: string;
  step: number;
}

/** An option that isn't here is refused by name (a `TypeError`): a misspelt `approve` or limit would hold a program to nothing. The same goes for `Budget`, `Server` and what `createRunner` and `replay` take. */
export interface RunOptions {
  /** Capabilities granted: tools only, as `Tracker.SearchIssues`, `Tracker` or `Tool`. */
  grant?: string[];
  budget?: Budget;
  /**
   * Asked before each call the grant and the budget allow. Only `true` lets it be made: anything
   * else, or an error, is a no, which the program gets as a `ToolError.Failed` with the reason if
   * a string was given. While it waits, the run's `ms` counts only the time the program is busy.
   * It waits as long as you do: give up by answering. Never asked in a replay.
   */
  approve?: (call: Asked) => boolean | string | Promise<boolean | string>;
  /** In the host's own thread, its check too: steps, calls, what they send, buffers and output are limited, time and other memory aren't. */
  inline?: boolean;
  /** Keep a trace of every tool call, which `replay` answers from. Off unless asked for: it holds whatever the tools returned. */
  record?: boolean;
}

/** One tool call as a run recorded it. */
export interface TracedCall {
  capability: string;
  tool: string;
  /** The arguments as they were sent: JSON text. Of a call refused for its arguments, as the program wrote them. */
  arguments: string;
  /** The steps the program had taken when it made the call. */
  step: number;
  /** The answer, as JSON text; or how it failed. */
  answer?: string;
  failed?: { name: string; message: string };
  /** Set when the call reached the tool: not when a budget, a no or its arguments stopped it. */
  made?: true;
  /** When it was answered, among the others, from 0. A replay answers in this order. Missing when the run ended first. */
  settled?: number;
}

/** What a recorded run keeps (decision 0093): enough to run it again exactly, calling nothing. */
export interface Trace {
  cairnTrace: 3;
  compiler: string;
  /** `sha256:` of the program's text. */
  program: string;
  /** The pinned hash of each tool the program reaches. */
  tools: Record<string, string>;
  grant: string[];
  budget: Budget;
  calls: TracedCall[];
  outcome: RunResult["outcome"];
  steps: number | null;
  /** `sha256:` of what it printed. */
  output: string;
}

/**
 * Stands for a value that a later version may add, and is never one itself. So a `switch` over
 * every value needs a `default`, and a misspelt `"finnished"` is still an error.
 */
export type Later = "(a later version's)";

export interface Refusal {
  /** A later version may have more. */
  reason: "not granted" | "extern" | "tool changed" | "tool gone" | "stale trace" | "nothing to run" | "host" | Later;
  message: string;
  capability?: string;
  tool?: string;
  server?: string;
  line?: number;
  lines?: number[];
}

/** A call that came to nothing, or may have. */
export interface FailedCall {
  tool: string;
  capability: string;
  step: number;
  /** Whether it reached the tool. One that did may have done its work whatever came back. */
  made: boolean;
  /** The tool's own error, as the program got it; the reason it wasn't approved; or what stopped it. */
  message: string;
}

export interface RunResult {
  /**
   * `diverged` only in a replay: the program made a call the trace doesn't have there. `unable`
   * is the host's trouble and not the program's: its process didn't start, or stopped. A later
   * version may have more: take one you don't know for a run that didn't finish.
   */
  outcome: "errors" | "refused" | "finished" | "panicked" | "ended" | "budget" | "unable" | "diverged" | Later;
  /** What it printed, up to the budget's `output`. */
  output: string;
  /** Steps taken; `null` where the host ended the run, or can't say. `0` where nothing of the program ran. */
  steps: number | null;
  /** Calls made, by tool capability; one that wasn't approved wasn't made. */
  calls: Record<string, number>;
  /** Calls that failed, weren't allowed, were past a budget, or had no answer when the run ended. The program may have gone on after them, so a `finished` run can have some. */
  failures: FailedCall[];
  reach: Reached[];
  errors?: Diagnostic[];
  warnings?: Diagnostic[];
  refused?: Refusal[];
  panic?: { message: string; frames: string[]; line?: number | null };
  /** A `?` in its statements met an `Err` or a `None` (decision 0094). */
  ended?: { value: string; line: number | null };
  /** A later version may have more limits. */
  budget?: { limit: "steps" | "time" | "memory" | "output" | Later; max: number; line?: number | null };
  /** Why the host couldn't run it, or go on with it. */
  unable?: { message: string };
  /** Said of an inline run: what it couldn't limit. */
  inline?: string;
  /** With `record`. */
  trace?: Trace;
  /** In a replay: where it parted from its trace, what was recorded there and what was asked. */
  diverged?: { at: number; expected: { capability: string; arguments: string } | null; got: { capability: string; arguments: string } };
  replayed?: true;
  /** In a replay: it ended as recorded, at the same step, printing the same, with every recorded call made. */
  matches?: boolean;
}

export interface Runner {
  /** What a model is shown: each tool's signature and doc comments. */
  readonly signatures: string;
  check(code: string): Promise<Checked>;
  run(code: string, options?: RunOptions): Promise<RunResult>;
  /** The run again, its tools answered from `trace`; `changed` tries a changed program against the recorded answers. */
  replay(code: string, trace: Trace, options?: { changed?: boolean; inline?: boolean }): Promise<RunResult>;
}

export declare const TRACE_VERSION: 3;

/** What a result comes to, as text to send back to the model: what it printed, or its errors with their fixes, or why it was refused or stopped, and which calls it had already made. Control characters and those that turn text around are written as escapes; `result.output` is exact. */
export declare function explain(result: RunResult): string;

/** What to tell a model that has never seen Cairn, before `runner.signatures`. */
export declare const PRIMER: string;

export declare const DEFAULT_BUDGET: Readonly<Required<Budget>>;
/** `checkMs` is how long the check of one program may take, 10,000 unless given: it has a thread of its own, and one that takes longer is an error. */
export declare function createRunner(options: { tools: Record<string, Server>; checkMs?: number }): Promise<Runner>;
export declare function declareTools(server: string, list: unknown): Promise<string>;
export declare function fromMcp(client: { callTool(request: { name: string; arguments: unknown }): Promise<unknown> }): ToolCall;
export declare function fromFunctions(functions: Record<string, (args: any) => unknown>): ToolCall;
