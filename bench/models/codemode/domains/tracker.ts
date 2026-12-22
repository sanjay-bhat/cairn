/** A result: a value, or an error. */
type Result<T, E> = { ok: true; value: T } | { ok: false; error: E };
function ok<T>(value: T): Result<T, never> {
  return { ok: true, value };
}
function err<E>(error: E): Result<never, E> {
  return { ok: false, error };
}

/** An issue in the tracker. */
type Issue = { id: number; title: string; body: string; labels: string[]; open: boolean };

/** Why a call to the tracker or the chat failed. */
type ToolError = { kind: "notFound"; id: number } | { kind: "refused"; why: string };

/** The issue tracker's tools. */
interface Tracker {
  /** The issues in a state: "open", "closed" or "all", in increasing order of their ids. */
  search(state: string): Promise<Result<Issue[], ToolError>>;
  /** One issue, by its id. */
  get(id: number): Promise<Result<Issue, ToolError>>;
  /** Adds a label to an issue: `true` if it was added, `false` if the issue had it already. */
  label(id: number, label: string): Promise<Result<boolean, ToolError>>;
  /** Closes an issue with a comment: `true` if it was closed, `false` if it was closed already. */
  close(id: number, comment: string): Promise<Result<boolean, ToolError>>;
}

/** The team's chat. */
interface Chat {
  /** Posts a message to the team's channel. */
  post(message: string): Promise<Result<boolean, ToolError>>;
}
