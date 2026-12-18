# Research: improving the `cairn-lang` npm package, compared with other packages that ship a compiler as WebAssembly or native binaries

- Date: 2026-12-15
- By: an independent research agent. I only read and measured. I changed no repository file. My throwaway scripts are in the session scratchpad, and the only builds I ran were Rollup bundles written to the scratchpad.
- Read: `npm/cairn-lang/*`, `site/play/compiler.mjs`, `crates/cairn-wasm/src/lib.rs`, `scripts/build-npm.mjs`, `test-npm.mjs`, `test-plugin.mjs`, `test-starters.mjs`, `bench-crossing.mjs`, decisions 0007, 0049, 0065, 0068 and 0086, spec 06 ("A package") and 07 ("From TypeScript"), research E, `ci.yml`, `release.yml`, `crates/cairn-compiler/src/starter.rs`, `manifest.rs` (`check_pins`) and `templates/edge/`.
- Measured on this machine (Intel Mac, Node 24.20.0, the `compiler.wasm` in `npm/cairn-lang` built 15 Dec 17:43):
  - **Start-up:** `node -e 0` takes about 60 ms. `cli.mjs --version` takes 70–80 ms.
  - **Loading the compiler:** `WebAssembly.compile` of the compiler takes about 5.5 ms, and `loadCompiler` about 10 ms in total.
  - **A check of `apps/films` in one process:** 164 ms the first time, about 115 ms after that. The native command takes 53 ms.
  - **A check of `examples/12-shop`:** 24 ms the first time, 3 ms after that.
  - **Memory:** the compiler's memory settles at 36 MB after building the films project.
  - **The packed tarball:** `npm pack --dry-run` gives 888 KB, 2.86 MB unpacked.

## Summary, most important first

1. **Lock the publishing path to `main` before the first publish.** npm's trusted publishing matches the repository, the workflow filename and an optional environment. It does not match the branch. Phase branches here have no protection and are pushed directly, so a `release.yml` edited on `phase-4` could publish. To close that, name a GitHub Environment that only `main` may deploy to in the trusted-publisher setup, and use npm's staged publishing so each release waits for your 2FA approval.
2. **Make the published `compiler.wasm` a clean, versioned and verifiable build.**
   - **A path leak:** today's local build embeds the builder's home folder (`/Users/<name>/.cargo/registry/...`).
   - **No version:** `build-npm.mjs` never sets `CAIRN_VERSION`. A package built that way reports `0.0.0`, and its `cairn new` writes `"cairn-lang": "*"` into every starter.
   - **No pinned toolchain:** the Rust version isn't pinned.
   - **No licence text:** the tarball has no LICENSE files, which Apache-2.0 requires.
3. **Fix Windows before publishing.** Six path checks in `cli.mjs` and `vite.mjs` compare against `"/"`. On Windows that makes projects look like loose files, makes `run` refuse every project module, and makes the plugin refuse every npm package Rollup resolves alone. CI never runs the npm package on Windows, although the native binary ships for it.
4. **Make the two library exports usable.** Neither `cairn-lang/vite` nor `cairn-lang/compiler` has types, so a strict `vite.config.ts` gets TS7016. Calling `loadCompiler()` with no argument fails in Node ("fetch failed: not implemented... yet").
5. **One program per project in the plugin.** Importing two files of one project gives two builds and two instances in the bundle (measured). The state is doubled, entry statements would run twice, and a handle from one import would presumably be refused by the other.
6. **Bring the plugin up to what Vite users expect.**
   - Structured errors for the overlay: `id`, `loc` with an absolute file, and `frame`.
   - Watching new `.crn` files (Rollup's `addWatchFile` takes a folder).
   - Hook filters (Vite 8 runs on Rolldown).
   - `this.environment` in place of `options.ssr`.
   - A Vitest test.
   - A way to deliver the `.wasm` as a module import for Cloudflare's runtime, which refuses `WebAssembly.instantiate` from bytes.
7. **Speed: native binaries and wasm caching aren't worth it yet.** Node's own start-up (60 ms) is most of the CLI's time, and compiling the 2.75 MB module costs about 5 ms. The real gaps are elsewhere:
   - **Steady state:** about 2× native. Worth a cheap experiment with `opt-level = 3` and `wasm-opt`.
   - **Watch rebuilds:** each one starts the query database from nothing. Keeping a `Database` alive in `cairn-wasm` is where dev-server time will come from.
8. **Smaller items:**
   - Pinned npm modules only work with npm, and not in workspaces.
   - A panic inside the compiler loses its message.
   - `--version` should say it is the npm build.
   - The CLI should check for Node 22 and Wasm GC first.
   - The README should state there is no telemetry or network use.

---

## 1. Lock trusted publishing to `main`: a protected environment, and staged publishing

**What others do / what went wrong**
- **What the trusted-publisher setup matches** (https://docs.npmjs.com/trusted-publishers, opened):
  - It matches the org or user, the repository and the workflow filename. The environment name is optional.
  - It needs npm CLI ≥ 11.5.1 and Node ≥ 22.14.0, and `id-token: write`.
  - It only works on GitHub-hosted runners.
  - Provenance is automatic, but only when the repository is public.
- **Pitfalls from the same page:**
  - npm doesn't check the configuration when you save it. A mismatch only shows up at publish time, as `ENEEDAUTH`.
  - The fields are case-sensitive, and `repository.url` must match the repository exactly.
  - With `workflow_call` or `workflow_dispatch`, npm checks the calling workflow's name.
  - A new configuration expires unless it publishes within 2 days.
  - "Require two-factor authentication and disallow tokens" should be set once OIDC is proven to work.
- **Staged publishing is generally available** (https://docs.npmjs.com/staged-publishing and https://blog.github.com/changelog/2026-05-22-staged-publishing-and-new-install-time-controls-for-npm/, both opened):
  - `npm stage publish` (npm ≥ 11.15.0) queues a tarball, and a maintainer approves it with 2FA.
  - A trusted-publisher setup can be limited to staging only, so a plain `npm publish` is refused.
  - Setups created after 3 Sep 2026 default to staging (trusted-publishers page).
  - Staging a package that doesn't exist yet publishes a public placeholder, `0.0.0-stage`.
- **What went wrong for Nx** (https://nx.dev/blog/s1ngularity-postmortem, opened):
  - A `pull_request_target` workflow ran an attacker's PR title as a shell command.
  - The token was read/write, and `workflow_dispatch` on `publish.yml` was triggered against an attacker's branch carrying a swapped CI script. That leaked `NPM_TOKEN`.
  - Afterwards Nx moved to trusted publishers and made every CI publish need a manual 2FA approval.
- **What that means here.** Trusted publishing removes the stored token, but the branch problem stays: npm can't tell which branch the OIDC token came from unless an environment is named. `SECURITY.md` already records the same lesson for GitHub attestations ("a workflow on another branch can sign for the repository too").

**In this package**
- Add a `publish-npm` job to `release.yml`:
  - **Its inputs:** it runs after `publish` and downloads a tarball built by an earlier job that holds no secrets. It installs nothing and runs no repository code.
  - **Its rights:** `permissions: { id-token: write, contents: read }` on that job alone.
  - **Its environment:** `environment: npm`, set in GitHub to allow only `main` and optionally to need your review.
  - **Its command:** `npm stage publish <tarball>`.
- Check `npm --version` in the job and fail below 11.15.0. Don't upgrade npm with a script you haven't read.
- On npmjs.com:
  - Name the same environment in the trusted-publisher setup and choose stage-only.
  - Then set "disallow tokens".
- Write the steps down in `docs/` or `SECURITY.md`, including how users check provenance (`npm audit signatures`, already proposed in E-10).
- This also covers decision 0086 step 8 ("the first publication waits for the maintainer's word") for every later release, not just the first.

**Cost:** small (one job, two settings). **When:** before the first publish. **Confidence:** high on the mechanism. The fields npm matches are in its documentation; I didn't test an attack.

## 2. A clean, versioned, reproducible `compiler.wasm` in the release

**What others do / what went wrong**
- **The path leak is in today's build.** `strings` on today's `npm/cairn-lang/compiler.wasm` shows `/Users/<name>/.cargo/registry/src/index.crates.io-…/indexmap-2.14.2/...` and `/rustc/<hash>/library/...`. Panic locations survive `panic = "abort"`.
  - A build made in CI would carry `/home/runner/...` instead. A wasm built locally and published would leak your home path, and the bytes would differ by machine.
  - Cargo's `trim-paths` profile option is still unstable and off by default (https://doc.rust-lang.org/cargo/reference/unstable.html, opened). The stable route is `--remap-path-prefix`.
- **The toolchain floats.** `release.yml` and `site.yml` both use `rustup default stable` and there is no `rust-toolchain.toml`, so the same commit built twice months apart gives different bytes.
- **The version can drift.** `scripts/build-npm.mjs` sets `package.json`'s version but not `CAIRN_VERSION` for the cargo build. `version()` falls back to the crate's `0.0.0`, and `starter.rs` turns `0.0.0` into `"cairn-lang": "*"`.
  - So unless the release job happens to export `CAIRN_VERSION`, `npx cairn-lang --version` prints `0.0.0`.
  - And `cairn new edge` writes a starter that accepts any future version of the package, a hijacked one included.
  - `release.yml`'s `cli` job sets it at job level (line 61), but nothing guarantees an npm job will.

**In this package**
- **Version:** have `build-npm.mjs` pass `CAIRN_VERSION` = the `--version` value into cargo's environment. Have it, or `test-npm.mjs`, check that `cli.mjs --version` equals `package.json`'s version.
- **Toolchain:** pin it for release builds, either with a `rust-toolchain.toml` or an exact version in the release jobs.
- **Paths:** add `--remap-path-prefix=$CARGO_HOME=/cargo` and `--remap-path-prefix=$PWD=.` for the `browser` profile, for example in `.cargo/config.toml` under `[target.wasm32-unknown-unknown]` so native builds aren't affected. Add a CI check that `compiler.wasm` contains no `/Users/` or `/home/`.
- **Build:** build the npm tarball only in the release workflow, never from a laptop. Once the token is disallowed (section 1), nothing else can publish anyway.
- **Hashes:** put `compiler.wasm`'s sha256 in the release's `SHA256SUMS`, so the GitHub release, the site's playground and the npm tarball can be shown to carry the same compiler.
- **Later:** a scheduled job that rebuilds the published tag and compares the hash, a reproducibility check.

**Cost:** small, except the rebuild-and-compare job (medium). **When:** before the first publish, except the rebuild check (later). **Confidence:** high. I saw the leak, the unset version and the unpinned toolchain directly.

## 3. Licence texts, third-party notices and an SBOM

**What others do / what went wrong**
- **No licence text.** `npm pack --dry-run` lists README, the three `.mjs` files, `compiler.mjs`, `compiler.wasm` and `package.json`, and no licence file. `license` says `MIT OR Apache-2.0`, and Apache-2.0 asks that a copy of the licence go with the work.
- **The wasm has dependencies of its own.** The package says it has no npm dependencies, but `Cargo.lock` puts `wasm-encoder`, `wasmparser`, `indexmap`, `hashbrown`, `foldhash` and others inside the wasm.
  - An auditor's SBOM tool sees none of them: `npm sbom` only knows npm dependencies (from memory).
- **cargo-auditable** (https://github.com/rust-secure-code/cargo-auditable, opened):
  - It embeds the dependency list in a `.dep-v0` section and supports WebAssembly from v0.6.3.
  - It costs under 4 KB, and `cargo audit`, trivy, grype and syft read it. The page doesn't say how well each of them handles wasm.

**In this package**
- Have `build-npm.mjs` copy `LICENSE-MIT` and `LICENSE-APACHE` in and add them to `files`. Add a short `THIRD-PARTY.md` listing the crates in the wasm and their licences, generated from `Cargo.lock`.
- Later: build the wasm with `cargo auditable`, and attach a CycloneDX SBOM to the GitHub release (and `actions/attest-sbom`, from memory).

**Cost:** small (licences), medium (SBOM). **When:** licences before the first publish; SBOM later. **Confidence:** high (licences), medium (how well the tools read wasm).

## 4. Windows: path checks and a CI run

**What others do / what went wrong**
- Packages that ship one artifact for every platform still meet each platform's path rules.
- esbuild documents per-OS problems at length (https://esbuild.github.io/getting-started/, opened: "You cannot install esbuild on one OS, copy the node_modules directory to another OS"). For a wasm package the equivalent is path handling in the JavaScript.

**In this package.** These checks assume `/`. On Windows, `path.join` and `resolve` give backslashes (from memory: Node's `path` is win32 there). I found the problem by reading; I didn't run Windows.

| Place | What it checks | What happens on Windows |
|---|---|---|
| `cli.mjs:60` | A linked `.crn` file stays under the named folder | Linked files are wrongly dropped |
| `cli.mjs:237` | A project module stays inside the project | `run` refuses every project module |
| `cli.mjs:349` | A file is under the project's `src` or `tests` | `test` treats project files as loose files |
| `vite.mjs:42` | `entry()`: a package's entry stays inside the package | Throws for every npm package Rollup resolves alone |
| `vite.mjs:118` | A file is inside the project | False for every project, so a project file is built as a lone file |
| `vite.mjs:178` | A module path stays inside the project | Every project module is refused |

- **Fix:** one helper, `within(parent, child)`, built on `path.relative`: true when the relative path neither starts with `..` nor is absolute. Use `path.resolve` on Vite ids, which are forward-slash on Windows (from memory).
- **CI:** add a `windows-latest` row to CI's hosts job that runs `build-npm.mjs`, `test-npm.mjs` (against a Windows-built native `cairn`, which the release already builds) and `test-plugin.mjs`.
- `cairn fmt` already tolerates CRLF (`firstChange`). Byte-for-byte comparisons in tests may need `.gitattributes` with `eol=lf` for the corpus.

**Cost:** small (code), medium (CI minutes and first-run fixes). **When:** before the first publish. A broken Windows install is what people try first. **Confidence:** high on the six lines; I didn't run them on Windows.

## 5. The `vite` and `compiler` exports: types, a Node default, and how stable the API is

**What others do / what went wrong**
- **How TypeScript finds the types.** For `pkg/sub` mapped to `./sub.mjs` with no `types` condition, TypeScript looks for a sibling `./sub.d.mts`. If it finds none, the import resolves untyped, "leading to `any`-typed imports and a `noImplicitAny` error" (https://www.typescriptlang.org/docs/handbook/modules/reference.html, opened). That error is TS7016 (code from memory).
- **What publint checks** (https://publint.dev/rules, opened): `EXPORTS_TYPES_SHOULD_BE_FIRST`, `TYPES_NOT_EXPORTED`, `FILE_NOT_PUBLISHED`, `USE_FILES` and others.
- **What similar packages export** (`npm view`, run against the public registry):
  - `lightningcss-wasm` and `@astrojs/compiler` both put `types` first in each export.
  - Both use `node` versus `browser`/`default` conditions, and both export the `.wasm` file itself (`./lightningcss_node.wasm`, `./astro.wasm`).
  - `@rollup/wasm-node` gives `types` for every subpath.
  - `typescript@7.0.2` puts its programmatic API under `./unstable/*` (`./unstable/sync`, `./unstable/async`), which is an honest way to ship an API that may change.
- **Measured here:**
  - `loadCompiler()` with no argument, in Node 24, fails with "fetch failed: not implemented... yet". `fetch` doesn't read `file:` URLs, so only callers that pass bytes, as `cli.mjs` and `vite.mjs` do, work.
  - `require("…/vite.mjs")` works on Node 24 (require of an ES module). There is no top-level await in `vite.mjs`, `compiler.mjs` or `project.mjs`, so a CommonJS config can load the plugin.

**In this package**
- Add `vite.d.mts`: `export interface CairnOptions { grant?: string[]; modules?: string[] }` and `export default function cairn(options?: CairnOptions): Plugin`.
  - Either type `Plugin` structurally, or import the type from `vite` and declare `vite`/`rollup` as optional peers (`peerDependenciesMeta: { vite: { optional: true } }`, so nothing is installed).
- Add `compiler.d.mts` for `loadCompiler`, `CompilerCrash` and the shapes `check`, `build`, `format` and `version` return.
- Put `types` first in each `exports` entry, add both files to `files`, and run publint and are-the-types-wrong in CI. Both are dev tools, run with scripts off.
- In `site/play/compiler.mjs`, read a `file:` URL with `fs.readFile` (dynamic `import("node:fs/promises")`, as the plugin's own glue already does) before falling back to `fetch`.
- Decide what `request`/`test` are. They are an internal JSON protocol, and exporting them as `cairn-lang/compiler` makes them public API from the first publish. Either document `check`/`build`/`format` as the stable part and mark `request`/`test` internal, or follow TypeScript and export the module as `cairn-lang/unstable/compiler` until Phase 8.
- Optionally export `./compiler.wasm`, so a page that serves it itself can find it.

**Cost:** small. **When:** before the first publish (the export map is hard to change after). **Confidence:** high.

## 6. The plugin: one program per project

**What others do.** Compilers whose output is one program build it once, however many files import it (Svelte, Vue and Astro compile per file because their files are separate modules; this case differs). I inferred that convention; I didn't open a source for it.

**Measured here.** I copied `tests/plugin` to the scratchpad and made an app importing `Format` from `shop/src/money.crn` and `Orders` from `shop/src/orders/count.crn`. Rollup's output:
- **Builds:** `load` built the project twice (about 206 ms for the tiny fixture).
- **Instances:** the bundle has two `await instantiate(` calls.
- **The wasm:** a single `shop-*.wasm` asset (Rollup merged the identical bytes).

Each import gets its own instance, and each import also exports every `public` function of the whole project. Consequences:
- **State is split:** globals, an `Http.Serve`, logs.
- **Entry statements run twice:** an entry file's top-level statements, which decision 0049 says run on import, would run once per import.
- **Handles break across imports:** a handle (opaque type, class) that came out of one import is, by decision 0086's "takes back only as the type it went out as", presumably refused by the other. I inferred this; I didn't test it.

**In this package (`vite.mjs`)**
- Build each project once, as a virtual module `\0cairn-project:<root>` that holds the one instance.
- Have each `.crn` file in the project re-export from it: either the whole project's functions, as today, or better, only the functions its own namespace declares, so `import { Find } from "./orders.crn"` means what it says.
- Key the cache on the project root and invalidate it on any watched change.
- Add the two-imports case to `test-plugin.mjs`.

**Cost:** medium. **When:** before the first publish if possible, since it changes what an import gives. Otherwise soon after, with a release note. **Confidence:** high on the double instance; medium on the handle consequence.

## 7. The plugin: overlay errors, new files, filters, environments, Vitest

**What others do / what went wrong**
- **The error overlay** (`packages/vite/src/client/overlay.ts`, opened from Vite's main branch):
  - It shows `plugin`, `message`, `loc.file:line:column` (or `id`), `frame` and `stack`.
  - It strips the frame out of the message when `frame` is given.
  - It makes `file:line:col` a click-to-open link only for absolute paths.
- **Rollup's plugin docs** (https://rollupjs.org/plugin-development/, opened):
  - `this.addWatchFile` accepts "an absolute path to a file or directory".
  - `watchChange` reports `create`/`update`/`delete`.
  - Hook filters exist for `resolveId`, `load` and `transform`.
- **Vite's plugin docs** (https://vite.dev/guide/api-plugin, opened):
  - Hook filters "reduce the communication overhead" between Rust and JavaScript under Rolldown.
  - Filters need Rollup 4.38+ and Vite 6.3+, with a manual check inside the hook for older versions.
- **Vite's environment docs** (https://vite.dev/guide/api-environment-plugins, opened):
  - `this.environment` replaces the `ssr` boolean.
  - `hotUpdate` is per environment.
  - Plugin state should be keyed by environment.
- **Cloudflare** (https://developers.cloudflare.com/workers/runtime-apis/webassembly/index.md, opened): "WebAssembly.instantiate() only supports pre-compiled modules". A wasm file is imported as a module (https://developers.cloudflare.com/workers/platform/webassembly/javascript, opened).
- `tests/hosts` pins Vite 8.4.4, which depends on `rolldown ~1.5.0`, so the plugin already runs under Rolldown.

**In this package (`vite.mjs`, and `crates/cairn-wasm` for the data)**
- **Errors.** Return the diagnostics as JSON from `request` (`Diagnostic::to_json` already exists for the playground's `check`). For the first error, throw an object with:
  - `message`: its headline;
  - `id`: the absolute path;
  - `loc: { file: <absolute>, line, column }`;
  - `frame`: the rendered snippet;
  - and the full text for the rest.

  Paths in messages stay relative, as the native command prints them. `loc.file` is absolute so the overlay link opens the editor.
- **New files.** Call `this.addWatchFile(join(root, "src"))` and the same for `tests` (Rollup takes folders). In `configureServer`, listen for `server.watcher` `add`/`unlink` events on `.crn` files under a project you have built, and invalidate that project's module, so a new file is seen without touching an old one. This closes the gap 0086 records ("a file added … isn't seen").
- **Filters.** Add `filter: { id: /\.crn$|^\0cairn-/ }` to `load`. Keep the in-hook checks for older Rollup and Vite. `resolveId` must still see pinned packages, so filter it only where that still works.
- **Environments.** Use `this.environment?.config.consumer === "server"` where Vite provides it, and fall back to `options.ssr`.
  - Add an option, for example `wasm: "inline" | "asset" | "module"`. `"module"` would emit `import wasm from "./x.wasm"` for runtimes that can't compile bytes, such as workerd behind Cloudflare's Vite plugin.
  - Today's server branch inlines base64 bytes and passes them to `instantiate`, which the Cloudflare documentation says workerd refuses. I didn't run it under that plugin.
- **Memory.** The `served` and `loaders` maps grow with every dev rebuild. Keep only the newest entry per source file.
- **Tests.**
  - Add a Vitest run of the fixture. Vitest is how TypeScript projects would test a `.crn` import, and it runs the server path in worker pools.
  - Add a dev-server test that editing a `.crn` file reloads the page with the new answer. Today only Rollup's watch is tested for changes.
  - A full reload is the right HMR: a module instance can't be swapped while importers hold its functions, and a panicked instance is meant to stay finished.

**Cost:** medium overall. Errors and filters are small; the new-file watch and the wasm-as-module option are medium. **When:**
- Errors, filters and new files: before the first publish or just after.
- Environments and the workerd option: later. Do them first if the edge starter moves to Cloudflare's Vite plugin.

**Confidence:** high on the overlay fields and filters; medium on the exact Vite watcher wiring and on the workerd failure.

## 8. Speed: what is worth doing for a 2.75 MB module

**What others do / what went wrong**
- **esbuild** says its wasm build "can sometimes be 10x slower" than native and recommends it only as a last resort (https://esbuild.github.io/getting-started/, opened).
  - It ships native code as optional per-platform packages plus an install script that checks them.
  - That breaks under `--no-optional` together with `--ignore-scripts` ("the solution is to not do this"), and with `node_modules` copied between OSes.
  - npm's own bug with optional platform packages and a lockfile made on another OS (npm/cli#4828) is from memory: the page returned 502.
  - That Rollup 4's native parser led to `@rollup/wasm-node` is also from memory. That the package exists, at 4.71.1, I confirmed with `npm view`.
- **WebContainers (StackBlitz)** turn native addons off ("Cannot load native addon because loading addons is disabled"). The advice there is to use JavaScript or WebAssembly (https://developer.stackblitz.com/platform/webcontainers/troubleshooting-webcontainers, opened).
- **Chrome caches compiled wasm** only for `compileStreaming`/`instantiateStreaming`, for files of 128 kB or more, keyed by URL, after TurboFan finishes, and only with `Content-Type: application/wasm` (https://v8.dev/blog/wasm-code-caching, opened). The article doesn't cover Node.
- **Node's module compile cache** (Node 22.1, `module.enableCompileCache` 22.8) covers CommonJS, ES modules and TypeScript, not WebAssembly (https://nodejs.org/api/module.html#module-compile-cache, opened).

**Measured here**

| | First check of the films (ms) | Later checks (ms) | First check of 12-shop (ms) |
|---|---|---|---|
| V8 default | 164 | ~115 | 24 |
| `--liftoff-only` | 382 | ~356 | — |
| `--no-liftoff` | 771 | ~122 | 585 |
| `--no-wasm-tier-up` | 165 | ~115 | — |

- **Flags:** the default is already the best setting.
- **No disk cache in Node:** `v8.serialize(module)` returns 2 bytes, so there is no wasm cache on disk to be had in Node.
- **Where a CLI check's time goes:** about 60 ms of the roughly 111 ms is Node starting. The compiler adds about 10 ms to start and about 24 ms for the first small check.

**In this package**
- **Opt-level experiment.** The `browser` profile builds with `opt-level = "z"`, and `wasm-opt` isn't run on the compiler. Run a one-off CI comparison (not on the laptop) of `z`, `s` and `3`, each with and without `wasm-opt -O3`.
  - Measure the films check and the brotli size. There is room: 656 KB against decision 0007's 3 MB.
  - If one is clearly faster, give the npm build and the playground that profile.
- **Browser.** In `site/play/compiler.mjs`, try `WebAssembly.compileStreaming(response)` when the response's type is `application/wasm`, and fall back to today's array-buffer path. Repeat visits to the playground, and any page using `cairn-lang/compiler`, then get Chrome's cached optimised code.
- **`--version`.** In `cli.mjs`, answer `--version` from the build's recorded version without compiling the wasm. That saves only about 10 ms, but it is the command scripts call most.
- **Native binaries.** Leave them out. See "Advised against".

**Cost:** small for each. **When:** the opt-level experiment and streaming now or soon; the rest whenever convenient. **Confidence:** high on the measurements; medium that a different opt-level gains much (my expectation, not measured).

## 9. Keep the compiler's database between requests (watch and dev)

**What others do.** Language servers and watch-mode compilers keep incremental state. The native `cairn lsp` already does, through `db.rs`, which keeps a file's check until its text or the interface digest changes.

**In this package.** `crates/cairn-wasm/src/lib.rs` `request` runs `Database::new()` on every call, and the plugin keeps the instance (`compiler ??=`) but not the database. Every rebuild in Vite's dev server or Rollup's watch therefore re-checks the whole project: about 115 ms warm for the films' 5,800 lines, and it blocks the dev server's event loop.
- Add a request field such as `session: <root>`.
- Keep one `Database` per session in a `thread_local`, as `TESTING` already is.
- Have the JavaScript send only files whose text changed, plus a list of removed paths.
- The native `db.rs` test that a kept check says what a fresh one would is the guard that makes this safe. `test-npm.mjs` can compare a session's answers with a fresh request after scripted edits.
- Code generation is whole-program and stays a full run.
- How much this saves isn't measured. The check is most of the 115 ms, so a one-file edit should drop well below it.

**Cost:** medium. **When:** later; it fits the Phase 8 `cairn dev` work, or right after the first publish if dev-server speed draws complaints. **Confidence:** medium.

## 10. Pinned npm modules in workspaces and with pnpm, Yarn or Bun

**What others do.** TypeScript shops commonly use npm workspaces or pnpm. npm workspaces keep one `package-lock.json` at the workspace root and hoist packages to the root `node_modules`. pnpm's `node_modules` are links into `.pnpm`. These are general facts from memory.

**In this package.**
- `project.mjs` `installed()` reads `package-lock.json` and `node_modules/<name>` only beside `cairn.toml`.
- `manifest::check_pins` fails with "there is no package-lock.json beside cairn.toml", and refuses a `link: true` entry.
- So a Cairn project with a pinned module inside an npm workspace member is always refused, and pnpm, Yarn and Bun projects are refused with a message that tells them to use npm.

Do this:
- **Now:** when no lock sits beside `cairn.toml`, look upward (stopping at `.git`, as `projectAbove` does) for `pnpm-lock.yaml`, `yarn.lock`, `bun.lock` or a workspace-root `package-lock.json`. Say exactly which one was found and that only npm's lock beside the project is supported yet.
- **Later:** support the npm-workspace case. Find the root lock, read the entry `packages/<member>/node_modules/<name>` or the hoisted `node_modules/<name>`, and hold the integrity just as today.

**Cost:** small (message), medium (workspace support). **When:** message before the first publish; workspaces later. **Confidence:** high on the current refusal (code read); medium on the workspace lock layout (memory).

## 11. A panic inside the compiler should keep its message

**What others do.** Tools built to wasm usually install a panic hook that records the message before aborting, as `console_error_panic_hook` does for wasm-bindgen users (from memory).

**In this package.** The `browser` profile uses `panic = "abort"`. `cairn-wasm` sets no hook, and `wasm32-unknown-unknown` has nowhere to print (from memory), so a compiler bug arrives as a bare `unreachable` trap. `CompilerCrash` then says "this is a bug in Cairn" with no message and no place.
- Set a `std::panic::set_hook` in `cairn-wasm` that writes the message and location into slot 0 before the abort.
- Have `compiler.mjs` read that slot in `guarded`'s catch and put it in `CompilerCrash.message`, along with the compiler version.
- Optionally, have `cli.mjs` offer to write the failing request to a local file to attach to an issue. Never upload it.

**Cost:** small. **When:** now. **Confidence:** medium-high.

## 12. Developer experience: version, preflight, README, starter

**What others do.** esbuild's install script checks that the binary matches the package version (getting-started page, opened). Other comparable tools (Biome, Prettier) keep their npm package version in step with the binary; that is from memory.

**In this package**
- **`--version`** should say what it is, for example `cairn 0.12.0 (npm, WebAssembly)`. People will have both builds, and once `cairn-lang` is installed globally both commands are called `cairn`.
- **Pinning in the README:** say `npx cairn-lang@<version>`, or a `devDependency` with `npm exec cairn`, so CI uses the version the project tested.
  - Never write `npx cairn`: your notes record that `cairn` on npm belongs to someone else.
  - The CLI's own hints ("Run `cairn --help`") are fine inside an installed project. The README's quick-start lines should all say `npx cairn-lang`.
- **Preflight** at the top of `cli.mjs`:
  - Check that Node is 22 or later and that Wasm GC is there (`WebAssembly.validate` on a tiny GC module).
  - Say so plainly if not. `engines` is only advisory, and on an older Node, `run` and `test` would fail with a `CompileError`.
- **README:**
  - "No telemetry and no network: the CLI makes no requests". This is true by reading `cli.mjs`.
  - Least-privilege use: `check` runs under `node --permission --allow-fs-read=<project>` (measured, works).
  - Deno and Bun: measured that `check`, `run` and `test` work under the pinned Deno 2.9.6 and Bun 1.4.5 (`bun cli.mjs …`, `deno run -A cli.mjs …`). Say so, or say they aren't promised, and add one line of each to CI if promised.
  - Troubleshooting: Windows, workspaces, `--ignore-scripts`.
- **Starter:** have `templates/edge` include an `.npmrc` with `ignore-scripts=true`, so decision 0068's rule holds beyond the README's `npm install --ignore-scripts`. Check first that wrangler and workerd work without scripts; the starter test already installs that way.

**Cost:** small. **When:** before the first publish. **Confidence:** high.

---

## Advised against, and why

- **Native binaries in optional per-platform packages, as esbuild and Biome do, for now.**
  - The measured CLI floor is Node's own 60 ms, and the compiler adds about 10 ms to start. Native would save maybe 50–100 ms per call and halve big checks.
  - In exchange: several packages to build, sign and keep in step, and esbuild's documented failures with optional packages and copied `node_modules`.
  - It would also give up decision 0049's one-file supply chain, and it doesn't work in WebContainers.
  - Revisit only if `lsp` from npm becomes a goal, or the opt-level experiment and the kept database (sections 8 and 9) still leave large projects slow.
- **Caching compiled wasm on disk in Node, or Node's compile cache.** There is no supported wasm cache: `v8.serialize` gave 2 bytes. Compiling takes about 5 ms. The compile cache covers JavaScript only, and there are about 900 lines of it.
- **Tuning V8 flags.** Measured: the defaults are the fastest (table in section 8).
- **Worker threads in the plugin, for now.** About 115 ms per rebuild of a 5,800-line project doesn't justify the complexity. Do the kept database first; a worker can come with it if needed.
- **A disk cache of plugin results across `vite build` runs.** It saves around 100 ms per project per cold build, and adds invalidation bugs (compiler version, lock and pins).
- **Hot-swapping a module instance in place.** A full reload is correct: exported functions are bound, and a panicked instance is meant to stay finished.
- **A CommonJS build.** `require()` of the ES-module plugin works on Node 24 (measured) and on 22.12+ (from memory). A second format doubles what is tested.
- **An install script of any kind**, not even esbuild's version check. It breaks the "nothing runs at install" promise that the pins rely on.
- **Publishing to JSR now.** Deno already runs the npm package (measured), and a second registry is a second publishing path to secure.
- **A `create-cairn-lang` package now.** `cairn new edge` already works both ways. One starter doesn't justify a second package to publish and sign. Reconsider when there are several starters.

## Outside my scope, but worth knowing

- **A `cairn test` failure in the current working tree.** With the uncommitted loader changes, `cairn test` in `examples/12-shop` fails "Identifier 'put' has already been declared". It fails with `target/release/cairn` (built 17:42) and with the npm package; `target/debug/cairn` (17:36) passes. Bun alone reported all tests passed. This is presumably the in-progress crossing work, but check it before the next commit.

## Ranked table

| Rank | Proposal | Value | Cost | When |
|---|---|---|---|---|
| 1 | Publishing locked to `main`: protected environment and staged, stage-only trusted publishing | High (stops publishing from an unprotected branch) | Small | Before first publish |
| 2 | Clean release `compiler.wasm`: `CAIRN_VERSION` set by `build-npm.mjs`, paths remapped, toolchain pinned, hash in `SHA256SUMS` | High (fixes the `"*"` starter pin, the home-path leak and the version) | Small | Before first publish |
| 3 | Windows path checks fixed, and Windows in CI's npm job | High (projects broken on Windows today) | Small–medium | Before first publish |
| 4 | Types for `vite` and `compiler`; `loadCompiler()` working in Node; the compiler API marked unstable or narrowed | High (strict TypeScript configs fail today) | Small | Before first publish |
| 5 | Licence texts and third-party notices in the tarball | Medium (licence compliance) | Small | Before first publish |
| 6 | One program per project in the plugin | High (double instances, cross-import handles) | Medium | Before first publish, or just after with a note |
| 7 | Plugin errors with `loc`/`frame`/`id`; new files watched; hook filters | Medium–high | Small–medium | Before or just after first publish |
| 8 | Compiler panic message kept | Medium (usable bug reports) | Small | Now |
| 9 | `--version` says npm; Node and Wasm GC preflight; README pinning, no-telemetry and runtimes; starter `.npmrc` | Medium | Small | Before first publish |
| 10 | Clear messages for workspaces and pnpm/Yarn/Bun locks; npm workspaces supported later | Medium | Small, then medium | Message now, support later |
| 11 | Opt-level and `wasm-opt` experiment; `compileStreaming` in browsers | Medium (could narrow the 2× gap) | Small | Soon |
| 12 | Vitest and dev-server reload tests; `this.environment`; dev maps pruned | Medium | Small–medium | After first publish |
| 13 | A wasm-as-module output for workerd and other runtimes that can't compile bytes | Medium (Cloudflare with Vite) | Medium | Later, sooner if the starter moves to Cloudflare's Vite plugin |
| 14 | A database kept between requests in `cairn-wasm` | Medium–high for large projects in dev | Medium | Later (with `cairn dev`) |
| 15 | cargo-auditable and an SBOM; a job that rebuilds the published tag and compares | Medium (auditors) | Medium | Later |

## Sources opened

- https://docs.npmjs.com/trusted-publishers
- https://docs.npmjs.com/staged-publishing
- https://blog.github.com/changelog/2026-05-22-staged-publishing-and-new-install-time-controls-for-npm/
- https://nx.dev/blog/s1ngularity-postmortem
- https://esbuild.github.io/getting-started/
- https://vite.dev/guide/api-plugin
- https://vite.dev/guide/api-environment-plugins
- https://rollupjs.org/plugin-development/ (both parts)
- https://raw.githubusercontent.com/vitejs/vite/main/packages/vite/src/client/overlay.ts
- https://v8.dev/blog/wasm-code-caching
- https://nodejs.org/api/module.html#module-compile-cache
- https://publint.dev/rules
- https://www.typescriptlang.org/docs/handbook/modules/reference.html
- https://developer.stackblitz.com/platform/webcontainers/troubleshooting-webcontainers
- https://github.com/rust-secure-code/cargo-auditable
- https://doc.rust-lang.org/cargo/reference/unstable.html
- https://developers.cloudflare.com/workers/runtime-apis/webassembly/index.md
- https://developers.cloudflare.com/workers/platform/webassembly/javascript
- `npm view` metadata for `esbuild-wasm`, `@swc/wasm`, `@biomejs/wasm-nodejs`, `typescript`, `prettier`, `@biomejs/biome`, `@rollup/wasm-node`, `lightningcss-wasm`, `@astrojs/compiler` and `svelte`.

Tried and failed: https://github.com/npm/cli/issues/4828 (502), so claims about it are from memory. Claims marked "from memory" were not checked against a source in this session.
