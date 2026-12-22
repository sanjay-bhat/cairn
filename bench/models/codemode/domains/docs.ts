/** A result: a value, or an error. */
type Result<T, E> = { ok: true; value: T } | { ok: false; error: E };
function ok<T>(value: T): Result<T, never> {
  return { ok: true, value };
}
function err<E>(error: E): Result<never, E> {
  return { ok: false, error };
}

/** Why a file tool or a fetch failed. */
type DocError =
  | { kind: "missing"; path: string }
  | { kind: "unreadable"; path: string }
  | { kind: "denied"; path: string }
  | { kind: "unreachable"; url: string };

/** The project's files. */
interface Files {
  /** The paths of the files in a folder and in the folders under it, in sorted order, as "docs/a.md". */
  paths(folder: string): Promise<Result<string[], DocError>>;
  /** A file's text. */
  read(path: string): Promise<Result<string, DocError>>;
  /** Writes a file, replacing what it held. */
  write(path: string, text: string): Promise<Result<boolean, DocError>>;
}

/** The web. */
interface Web {
  /** A page's text. */
  fetch(url: string): Promise<Result<string, DocError>>;
}
