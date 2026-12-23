#!/usr/bin/env bash
# Works out the next release from the commits since the last v* tag (see CONTRIBUTING.md).
# Writes version=, tag=, prerelease= and skip= to $GITHUB_OUTPUT (or stdout) and the notes to release-notes.md.
#
# Until v0.1.0 (the end of roadmap Phase 5, decision 0096), every release is a 0.0.x pre-release: the patch number goes up
# whatever the commit type. After it, a breaking change moves the minor number while we are at 0.x, and everything else,
# a new feature too, the patch (decision 0108); from 1.0, a feature moves the minor and a breaking change the major. A commit can name the version instead, on a line of its own at
# the end of its message, and v0.1.0 is made that way (decision 0106): `Release-As: 0.1.0`. No tag is ever made by hand:
# a tag starts no build, and can't be moved or taken back. scripts/test-next-version.sh holds this script to all of it.
set -euo pipefail

last=$(git describe --tags --abbrev=0 --match 'v[0-9]*' 2>/dev/null || true)
if [ -n "$last" ]; then range="$last..HEAD"; base=${last#v}; else range="HEAD"; base="0.0.0"; fi

# A subject may start with a header before its type ("🐸 Kermitted feat: ..."; see
# .githooks/prepare-commit-msg): it is read from the type on.
subjects=$(git log "$range" --no-merges --format='%s' \
  | sed -E 's/^[^:]* ((feat|fix|spec|docs|chore|perf|test|refactor|style|ci|build)(\([^)]*\))?!?:)/\1/')
bodies=$(git log "$range" --no-merges --format='%b')
out=${GITHUB_OUTPUT:-/dev/stdout}

if [ -z "$subjects" ]; then
  echo "skip=true" >> "$out"
  exit 0
fi

IFS=. read -r major minor patch <<< "$base"
if [ "$major" -eq 0 ] && [ "$minor" -eq 0 ]; then
  patch=$((patch + 1))
elif grep -qE '^[a-z]+(\([^)]*\))?!:' <<< "$subjects" || grep -q '^BREAKING CHANGE:' <<< "$bodies"; then
  if [ "$major" -eq 0 ]; then minor=$((minor + 1)); patch=0; else major=$((major + 1)); minor=0; patch=0; fi
elif [ "$major" -gt 0 ] && grep -qE '^feat(\([^)]*\))?:' <<< "$subjects"; then
  minor=$((minor + 1)); patch=0
else
  patch=$((patch + 1))
fi
version="$major.$minor.$patch"
# `Release-As:`, wherever it is said in these commits. What isn't one version later than the last stops the release here,
# before anything is built.
named=$(grep -iE '^Release-As:' <<< "$bodies" | sed -E 's/^[^:]*:[[:space:]]*//; s/[[:space:]]+$//' | sort -u || true)
if grep -qiE '^Release-As:' <<< "$bodies"; then
  if ! grep -qxE '(0|[1-9][0-9]{0,5})(\.(0|[1-9][0-9]{0,5})){2}' <<< "$named" || [ "$(wc -l <<< "$named")" -ne 1 ]; then
    echo "error: \`Release-As:\` names one version, like \`Release-As: 0.1.0\`, and these commits say: $(tr '\n' ' ' <<< "$named")" >&2
    exit 1
  fi
  IFS=. read -r a b c <<< "$named"
  IFS=. read -r x y z <<< "$base"
  if ! { [ "$a" -gt "$x" ] || { [ "$a" -eq "$x" ] && { [ "$b" -gt "$y" ] || { [ "$b" -eq "$y" ] && [ "$c" -gt "$z" ]; }; }; }; }; then
    echo "error: \`Release-As: $named\` isn't later than the last release, $base" >&2
    exit 1
  fi
  version=$named
  IFS=. read -r major minor patch <<< "$version"
fi
prerelease=false
if [ "$major" -eq 0 ] && [ "$minor" -eq 0 ]; then prerelease=true; fi

{
  section() {  # title, pattern
    local lines
    lines=$(grep -E "$2" <<< "$subjects" | sed -E 's/^[a-z]+(\([^)]*\))?!?: */- /' || true)
    if [ -n "$lines" ]; then printf '### %s\n\n%s\n\n' "$1" "$lines"; fi
  }
  section "Breaking changes" '^[a-z]+(\([^)]*\))?!:'
  section "New" '^feat(\([^)]*\))?:'
  section "Spec" '^spec(\([^)]*\))?:'
  section "Fixed" '^fix(\([^)]*\))?:'
  section "Faster" '^perf(\([^)]*\))?:'
  other=$(grep -vE '^(feat|spec|fix|perf)(\([^)]*\))?!?:' <<< "$subjects" | sed -E 's/^[a-z]+(\([^)]*\))?: *//; s/^/- /' || true)
  if [ -n "$other" ]; then printf '### Other\n\n%s\n\n' "$other"; fi
} > release-notes.md

echo "skip=false" >> "$out"
echo "version=$version" >> "$out"
echo "tag=v$version" >> "$out"
echo "prerelease=$prerelease" >> "$out"
