// `cairn-lang/vite`: the plugin for Vite and Rollup (decision 0049).
import type { Plugin } from "vite";

/** What the plugin is told. An option it doesn't know is refused. */
export interface CairnOptions {
  /**
   * The capabilities the program may use, by name (`"Net"`, `"Clock"`, `"Db.Read"`), and files by
   * their folder (`"Fs.Read(./data)"`), found from where the bundle runs. Only these count: a program that uses another fails the build, naming the chains of calls
   * that need it.
   */
  grant?: string[];
  /**
   * The JavaScript modules the program's `extern`s may bind, by the name they give. A
   * project's `cairn.toml` says where each comes from; anything else is resolved by name.
   */
  modules?: string[];
  /**
   * What to do with `pricing.crn.d.ts`, the types TypeScript reads for `import "./pricing.crn"`.
   * `"write"` (the default) writes it beside each imported file whenever the program's types
   * change. `"check"` writes nothing, and fails a build in which it is missing or out of
   * date: for CI. `false` leaves it alone.
   */
  types?: "write" | "check" | false;
}

/** Importing a `.crn` file builds its program and gives its `public` functions. */
export default function cairn(options?: CairnOptions): Plugin;
