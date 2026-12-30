#!/usr/bin/env bash
# Works out the next release from the commits since the last v* tag (see CONTRIBUTING.md).
# Writes version=, tag=, prerelease= and skip= to $GITHUB_OUTPUT (or stdout) and the notes to release-notes.md.
#
# Until v0.1.0 (the end of roadmap Phase 5, decision 0096), every release is a 0.0.x pre-release: the patch number goes up
# whatever the commit type. After it, a breaking change moves the minor number while we are at 0.x, and everything else,
# a new feature too, the patch (decision 0108); from 1.0, a feature moves the minor and a breaking change the major. A commit can name the version instead, on a line of its own among
# the trailers that end its message, and v0.1.0 is made that way (decision 0106): `Release-As: 0.1.0`. No tag is ever made by hand:
# a tag starts no build, and can't be moved or taken back. scripts/test-next-version.sh holds this script to all of it.
set -euo pipefail

last=$(git describe --tags --abbrev=0 --match 'v[0-9]*' 2>/dev/null || true)
if [ -n "$last" ]; then range="$last..HEAD"; base=${last#v}; else range="HEAD"; base="0.0.0"; fi

# A subject may start with a header before its type ("🐸 Kermitted feat: ..."; see
# .githooks/prepare-commit-msg): it is read from the type on.
plain() { sed -E 's/^[^:]* ((feat|fix|spec|docs|chore|perf|test|refactor|style|ci|build)(\([^)]*\))?!?:)/\1/'; }
subjects=$(git log "$range" --no-merges --format='%s' | plain)
# `BREAKING CHANGE:` counts in a message's last paragraph, where a footer goes, and not where one is only written about.
breaking=$(git log "$range" --no-merges -z --format='%b' | perl -0 -ne 's/\0//; s/\s+\z//; my $last = (split /\n[ \t]*\n/)[-1] // ""; print "yes\n" if $last =~ /^BREAKING CHANGE: /m')
out=${GITHUB_OUTPUT:-/dev/stdout}

if [ -z "$subjects" ]; then
  echo "skip=true" >> "$out"
  exit 0
fi

IFS=. read -r major minor patch <<< "$base"
# Once releases are stable, `chore:` alone makes none: a dependency's weekly update would otherwise be a stable release
# that nobody wrote (decision 0112). It goes out with the next one. An update that fixes something is committed as `fix:`.
if { [ "$major" -gt 0 ] || [ "$minor" -gt 0 ]; } && [ -z "$breaking" ] && ! grep -qvE '^chore(\([^)]*\))?:' <<< "$subjects" \
  && [ -z "$(git log "$range" --no-merges --format='%(trailers:key=Release-As)' | sed '/^$/d')" ]; then
  echo "skip=true" >> "$out"
  exit 0
fi
if [ "$major" -eq 0 ] && [ "$minor" -eq 0 ]; then
  patch=$((patch + 1))
elif grep -qE '^[a-z]+(\([^)]*\))?!:' <<< "$subjects" || [ -n "$breaking" ]; then
  if [ "$major" -eq 0 ]; then minor=$((minor + 1)); patch=0; else major=$((major + 1)); minor=0; patch=0; fi
elif [ "$major" -gt 0 ] && grep -qE '^feat(\([^)]*\))?:' <<< "$subjects"; then
  minor=$((minor + 1)); patch=0
else
  patch=$((patch + 1))
fi
version="$major.$minor.$patch"
# `Release-As:` among a commit's trailers, the newest that has one: a wrong one is put right by the next commit, and one
# that a message only quotes is no trailer. What isn't one version later than the last stops the release here, before
# anything is built.
named=$(git log "$range" --no-merges --format='%(trailers:key=Release-As,separator=%x2C)' | sed '/^$/d')
if [ -n "$named" ]; then
  named=$(sed -E 's/^[^:]*:[[:space:]]*//; s/[[:space:]]+$//' <<< "${named%%$'\n'*}")
  if ! [[ "$named" =~ ^(0|[1-9][0-9]{0,5})(\.(0|[1-9][0-9]{0,5})){2}$ ]]; then
    echo "error: \`Release-As:\` names one version, like \`Release-As: 0.1.0\`, and the newest says: $named" >&2
    echo "help: a later commit that ends with the right one is used instead" >&2
    exit 1
  fi
  IFS=. read -r a b c <<< "$named"
  IFS=. read -r x y z <<< "$base"
  if ! { [ "$a" -gt "$x" ] || { [ "$a" -eq "$x" ] && { [ "$b" -gt "$y" ] || { [ "$b" -eq "$y" ] && [ "$c" -gt "$z" ]; }; }; }; }; then
    echo "error: \`Release-As: $named\` isn't later than the last release, $base" >&2
    echo "help: a later commit that ends with the right one is used instead" >&2
    exit 1
  fi
  version=$named
  IFS=. read -r major minor patch <<< "$version"
fi
# `Replaces: <commit>` among a commit's trailers: that one was never released, and what its subject says isn't so any
# more, so the notes leave it out. The version is worked out from all of them. One that names nothing since the last
# release is said here and passed over: a commit can't be changed once it is on main.
gone=""
while read -r _ named; do
  [ -n "$named" ] || continue
  full=""
  if [[ "$named" =~ ^[0-9a-f]{7,40}$ ]]; then full=$(git log "$range" --no-merges --format='%H' | grep "^$named" || true); fi
  if [[ "$full" =~ ^[0-9a-f]{40}$ ]]; then gone="$gone $full"
  else echo "warning: \`Replaces: $named\` is no commit since the last release" >&2; fi
done < <(git log "$range" --no-merges --format='%(trailers:key=Replaces,separator=%x0A)')
listed=$(git log "$range" --no-merges --format='%H %s' | while read -r commit subject; do
  [[ " $gone " == *" $commit "* ]] || printf '%s\n' "$subject"
done | plain)
# What a commit says to write instead: its `BREAKING CHANGE:` paragraph, on one line, for the notes to have under its
# subject (docs/promises.md promises that they do). A trailer straight after it is no part of it.
told() {
  git log -1 --format='%b' "$1" | awk '
    BEGIN { fresh = 1 }
    /^[ \t]*$/ { if (on) exit; fresh = 1; next }
    { if (fresh && sub(/^BREAKING CHANGE: /, "")) on = 1; fresh = 0 }
    on && /^[A-Z][A-Za-z]*(-[A-Za-z]+)+: / { exit }
    on { text = text (text == "" ? "" : " ") $0 }
    END { if (text != "") print "  " toupper(substr(text, 1, 1)) substr(text, 2) }' || true
}
breaks=$(git log "$range" --no-merges --format='%H' | while read -r commit; do
  if [[ " $gone " == *" $commit "* ]]; then continue; fi
  subject=$(git log -1 --format='%s' "$commit" | plain)
  if [[ "$subject" =~ ^[a-z]+(\([^\)]*\))?!: ]]; then
    printf '%s\n' "$subject" | sed -E 's/^[a-z]+(\([^)]*\))?!: */- /'
    told "$commit"
  fi
done)
prerelease=false
if [ "$major" -eq 0 ] && [ "$minor" -eq 0 ]; then prerelease=true; fi

{
  section() {  # title, pattern
    local lines
    lines=$(grep -E "$2" <<< "$listed" | sed -E 's/^[a-z]+(\([^)]*\))?!?: */- /' || true)
    if [ -n "$lines" ]; then printf '### %s\n\n%s\n\n' "$1" "$lines"; fi
  }
  if [ -n "$breaks" ]; then printf '### Breaking changes\n\n%s\n\n%s\n\n' "Run \`cairn check\` first: a program that has to change is told what to write. [What holds from here on, and how to move](https://cairnlang.ing/promises/)." "$breaks"; fi
  section "New" '^feat(\([^)]*\))?:'
  section "Spec" '^spec(\([^)]*\))?:'
  section "Fixed" '^fix(\([^)]*\))?:'
  section "Faster" '^perf(\([^)]*\))?:'
  other=$(grep -vE '^(feat|spec|fix|perf)(\([^)]*\))?!?:' <<< "$listed" | sed -E 's/^[a-z]+(\([^)]*\))?: *//; s/^/- /' || true)
  if [ -n "$other" ]; then printf '### Other\n\n%s\n\n' "$other"; fi
} > release-notes.md

echo "skip=false" >> "$out"
echo "version=$version" >> "$out"
echo "tag=v$version" >> "$out"
echo "prerelease=$prerelease" >> "$out"
