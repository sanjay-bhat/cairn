# The Cairn GitHub Action

On a pull request, it:

- runs `cairn check` and puts each error and warning on the diff, with the compiler's fix, saying whether the fix is certain (`cairn fix` applies it) or a guess;
- compares what the code can reach before and after the change (`cairn check --emit reach`) and posts the difference as one comment, kept up to date: capabilities newly needed and the chains of calls behind them, the interface's changed lines, new places that can stop the program (`Unwrap`, `[]`, `panic`, outside tests), and holes left behind;
- fails if there are errors.

All of it is read from the code, without running it (decision 0045, item 8).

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
      - uses: sanjay-bhat/cairn/action@v0.0.49
        with:
          path: .            # the project's folder, or a .crn file
```

| Input | Default | |
|---|---|---|
| `path` | `.` | The project's folder or a `.crn` file, relative to the repository's root |
| `version` | `latest` | The Cairn release to download, such as `v0.0.49` |
| `cairn` | | A `cairn` binary already on the runner; given, nothing is downloaded |
| `comment` | `true` | Post the summary on the pull request |
| `token` | `github.token` | For the download and the comment |

The release is checked against its own `SHA256SUMS` before it runs. It runs on Linux x64 and macOS. Use it with `pull_request`, never `pull_request_target`: it builds nothing, but it reads the pull request's code, and that code shouldn't run with a token that can write.
