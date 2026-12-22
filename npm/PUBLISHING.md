# Putting `cairn-lang` on npm's registry

The release workflow can stage each release's package on npm. A staged version is not public:
it goes out when the maintainer approves it on npmjs.com with their passkey. Nothing on GitHub
holds an npm token, and no merge publishes by itself ([decision 0096](../docs/decisions/0096-v0-1-ends-at-phase-5.md)).

The four things below were done on 22 December 2026, and 0.0.63 was the first version to go out this
way. They are kept for when a trusted publisher has to be made again. **Do them on the day of a
publish:** npm drops a trusted publisher that hasn't published within two days of being made.

## Once, by the maintainer

1. **GitHub, an environment only `main` can use.** Settings → Environments → New environment,
   named `npm`. Under *Deployment branches and tags* choose *Selected branches and tags* and add
   `main`. No secrets go in it.
2. **npm, a trusted publisher.** The package's Settings → Trusted Publisher → GitHub Actions:

   | Field | Value |
   |---|---|
   | Organization or user | `sanjay-bhat` |
   | Repository | `cairn` |
   | Workflow filename | `release.yml` |
   | Environment name | `npm` |
   | Allowed actions | staging only: leave `npm publish` and `npm dist-tag` off |

   npm doesn't check these when they are saved, and they can't be edited, only deleted and made
   again. They are case-sensitive.
3. **GitHub, the switch.** Settings → Secrets and variables → Actions → Variables: `NPM_STAGE`
   with the value `on`.
4. **Merge something into `main`.** The release's last job, `npm-stage`, stages the version.
   Approve it on npmjs.com under the package's *Staged Packages*.

Then, once it has worked: the package's Settings → Publishing access → *Require two-factor
authentication and disallow tokens*. The trusted publisher goes on working. The
placeholder's versions stay deprecated; a new one isn't, unless it says so on its page.

## Each release

Nothing, or approve it. Unapproved versions are never public. Before approving, hold what is
staged to the release (npm shows its own kinds of checksum, not the one in `SHA256SUMS`):

```sh
npm stage list cairn-lang
npm stage download <stage-id>
shasum -a 256 cairn-lang-*.tgz
```

The last line's number has to be the one beside that file in the release's `SHA256SUMS`: it is the
same file. The commands need npm 11.15 or later, signed in.

## Checking that a package is what the source makes

A release builds the package twice, in two folders on two machines, and stops if the two files
differ. To do it yourself, **use x86-64 Linux**, as the release does: the folder makes no
difference, but Rust builds a slightly different file on a Mac or on Windows (tried on
22 December 2026, the same commit on all three).

```sh
git checkout v0.0.X
rustup toolchain install "$(cat .github/rust-version)" --target wasm32-unknown-unknown
RUSTUP_TOOLCHAIN="$(cat .github/rust-version)" node scripts/build-npm.mjs --version 0.0.X
```

The last line it prints is the SHA-256 of `compiler.wasm`, the one file in the package that isn't
readable text. Compare it with the same file in the published package.
