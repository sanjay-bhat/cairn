#!/usr/bin/env bash
# Scores the project's evals before and after a pull request, on their recorded answers. The
# one part of the Action that runs the project's code, which whoever opened the pull request
# wrote. So:
#
# - it is granted nothing, whatever its own `cairn.toml` says (`--no-grants`): `Ffi` would be
#   any JavaScript, with this runner to itself;
# - it is started with none of the runner's settings: no token, no secret, and none of the
#   files a later step reads (GITHUB_ENV, GITHUB_PATH, GITHUB_OUTPUT);
# - what it prints is shown with the runner told to read no command in it;
# - the base is scored first, before anything of the pull request's has run.
set -euo pipefail

score() {
  env -i PATH="$PATH" HOME="$RUNNER_TEMP" TMPDIR="$RUNNER_TEMP" "$CAIRN" eval --no-grants --timeout 600 --format json "$TARGET"
}

echo '{}' > "$RUNNER_TEMP/cairn-evals-base.json"
if [ -n "${BASE:-}" ]; then
  git fetch --no-tags --quiet --depth=1 origin "$BASE"
  git worktree add --quiet --detach "$RUNNER_TEMP/cairn-evals-base" "$BASE"
  (cd "$RUNNER_TEMP/cairn-evals-base" && score) > "$RUNNER_TEMP/cairn-evals-base.json" 2> /dev/null || true
  git worktree remove --force "$RUNNER_TEMP/cairn-evals-base"
fi

code=0
score > "$RUNNER_TEMP/cairn-evals.json" 2> "$RUNNER_TEMP/cairn-evals.log" || code=$?
quiet=$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')
echo "::stop-commands::$quiet"
cat "$RUNNER_TEMP/cairn-evals.log"
# On a line of its own, however the last one ended.
echo
echo "::$quiet::"

node "$GITHUB_ACTION_PATH/cairn-action.mjs" evals "$RUNNER_TEMP/cairn-evals-base.json" "$RUNNER_TEMP/cairn-evals.json" "$code" > "$RUNNER_TEMP/cairn-evals.md"
cat "$RUNNER_TEMP/cairn-evals.md" >> "$GITHUB_STEP_SUMMARY"
cat "$RUNNER_TEMP/cairn-evals.md" >> "$RUNNER_TEMP/cairn-summary.md"
