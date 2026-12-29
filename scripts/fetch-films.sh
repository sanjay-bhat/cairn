#!/usr/bin/env bash
# Puts the film recommender in `apps/films`, which git ignores: it is a repository of its own
# (decision 0136), and Cairn's checks run it at the commit written here. To move to a newer
# one, change COMMIT, run this, and run the checks.
set -euo pipefail
cd "$(dirname "$0")/.."
REPO=https://github.com/sanjay-bhat/film_recommendation_engine_cairn.git
COMMIT=4c36a21e098bc8b48c371e00505635c8eb9ac48a
at=apps/films

# A hook is started with these set to this repository, and every git below would go to it.
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_PREFIX

if [ -d "$at" ] && [ ! -e "$at/.git" ] && [ -n "$(ls -A "$at")" ]; then
  echo "$at holds something that isn't the film recommender's repository: move it away first" >&2
  exit 1
fi
if [ -e "$at/.git" ] && [ "$(git -C "$at" rev-parse HEAD 2>/dev/null || true)" = "$COMMIT" ]; then
  echo "$at is at $COMMIT"
  exit 0
fi
if [ -e "$at/.git" ] && [ -n "$(git -C "$at" status --porcelain)" ]; then
  echo "$at has changes of its own: commit them there, or put them away, first" >&2
  exit 1
fi
mkdir -p "$at"
git -C "$at" init --quiet
# By the whole of its hash, so what comes is that commit or nothing.
git -C "$at" fetch --quiet --depth 1 "$REPO" "$COMMIT"
git -C "$at" -c advice.detachedHead=false checkout --quiet --detach "$COMMIT"
echo "$at is at $COMMIT"
