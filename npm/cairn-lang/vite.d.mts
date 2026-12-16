// `cairn-lang/vite`: the plugin for Vite and Rollup (decision 0049).
import type { Plugin } from "vite";

export interface CairnOptions {
  /**
   * The capabilities the program may use, by name (`"Net"`, `"Clock"`, `"Db.Read"`). Only
   * these count: a program that uses another fails the build, naming the chains of calls
   * that need it.
   */
  grant?: string[];
  /**
   * The JavaScript modules the program's `extern`s may bind, by the name they give. A
   * project's `cairn.toml` says where each comes from; anything else is resolved by name.
   */
  modules?: string[];
}

/** Importing a `.crn` file builds its program and gives its `public` functions. */
export default function cairn(options?: CairnOptions): Plugin;
