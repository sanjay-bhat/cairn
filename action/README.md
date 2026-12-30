# The Cairn GitHub Action

On a pull request, it:

- runs `cairn check` and puts each error and warning on the diff, with the compiler's fix, saying whether the fix is certain (`cairn fix` applies it) or a guess;
- compares what the code can reach before and after the change (`cairn check --emit reach`) and posts the difference as one comment, kept up to date: capabilities newly needed and the chains of calls behind them, the interface's changed lines, new places that can stop the program (`Unwrap`, `[]`, `panic`, outside tests), and holes left behind;
- with `evals: true`, runs `cairn eval` before and after the change and adds what each eval scored to the comment;
- fails if there are errors, or an eval didn't pass.

All but the evals is read from the code, without running it (decision 0045, item 8). The evals run it, which is why they are asked for by name: on their recorded answers, with no key and no model asked ([decision 0134](../docs/decisions/0134-evals.md)). It is the pull request's own code, so:

- **it is granted nothing,** whatever its `cairn.toml` grants its tests: an eval that needs the network, or JavaScript, is said to be "not run";
- **it is started without the runner's settings:** no token, no secret of an earlier step, and nothing that a later step reads;
- **the base is scored first,** and what the program prints can't give the runner a command.

An eval's score can be raised by asking less of it, so the table says when a `[Pass]` was lowered or taken off, when there are fewer rows or each is run less often, when the answers are another model's than they were or a person wrote them, and when an eval that ran before the change doesn't after it. It can't say that a recorded answer was changed by hand and still claims to be the model's: that is in the diff of `recordings/`.

```yaml
on: pull_request
permissions:
  contents: read
  pull-requests: write   # for the comment; without it, the summary is on the run's page
jobs:
  cairn:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: sanjay-bhat/cairn/action@v0.1.12   # the release it checks with, too
        with:
          path: .            # the project's folder, or a .crn file
```

| Input | Default | |
|---|---|---|
| `path` | `.` | The project's folder or a `.crn` file, relative to the repository's root |
| `version` | the pinned release | The Cairn release to download, such as `v0.1.12`, or `latest` |
| `cairn` | | A `cairn` binary already on the runner; given, nothing is downloaded |
| `evals` | `false` | Run the project's evals on their recorded answers, before and after. Needs Node.js 24 on the runner, and a `version` from `0.2.0` on |
| `comment` | `true` | Post the summary on the pull request |
| `token` | `github.token` | For the download and the comment |

**The pin is the compiler.** Pinned to a tag (`@v0.1.12`) or to a release's full commit, the Action downloads that release and no other, so a new Cairn never changes what your pull requests are held to until you move the pin ([decision 0107](../docs/decisions/0107-a-stop-and-a-pin-are-kept.md)). Pinned to a commit no release was made from, it stops and says so. Followed at a branch (`@main`), it uses the latest release. Up to v0.0.67 it always used the latest unless `version` named one.

The release is checked against its own `SHA256SUMS` before it runs. It runs on Linux x64 and macOS. Use it with `pull_request`, never `pull_request_target`: it reads the pull request's code, and with `evals: true` runs it, and that code shouldn't run with a token that can write.
