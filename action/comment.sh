#!/usr/bin/env bash
# One comment for each checked path, found again by its marker and kept up to date. A
# token that can't write (a fork's pull request) leaves the summary on the run's page.
set -uo pipefail
marker="<!-- cairn-action: $TARGET -->"
body="$RUNNER_TEMP/cairn-comment.md"
{ echo "$marker"; cat "$RUNNER_TEMP/cairn-summary.md"; } > "$body"
# The marker reaches jq through the environment, never written into the query.
export MARKER="$marker"
existing=$(gh api "repos/$REPO/issues/$PR/comments" --paginate \
  --jq '.[] | select(.user.login == "github-actions[bot]") | select(.body | startswith(env.MARKER)) | .id' 2>/dev/null | head -n 1)
if [ -n "$existing" ]; then
  gh api --method PATCH "repos/$REPO/issues/comments/$existing" -F "body=@$body" > /dev/null
else
  gh api --method POST "repos/$REPO/issues/$PR/comments" -F "body=@$body" > /dev/null
fi || echo "::notice::The summary couldn't be posted as a comment (the token can't write to pull requests); it is on this run's page."
