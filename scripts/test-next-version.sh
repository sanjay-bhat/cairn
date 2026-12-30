#!/usr/bin/env bash
# Holds scripts/next-version.sh to CONTRIBUTING.md's rules, in repositories of its own: each case is the last tag, the
# commits since, and the version that comes out ("pre" for a pre-release, "skip" for none, "stop" for a refusal).
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/next-version.sh"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# Nothing of whoever runs this: no hooks, no signing, no name.
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@example.test GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@example.test
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE 2>/dev/null || true
count=0

# try <last tag> <wanted> <commit message>... Each in a repository of its own, all at once.
try() {
  count=$((count + 1))
  one "$work/$count" "$@" &
}
one() {
  local repo=$1 tag=$2 wanted=$3 got said
  shift 3
  git init -q "$repo"
  git -C "$repo" commit -q --allow-empty -m "first"
  if [ "$tag" != none ]; then git -C "$repo" tag "$tag"; fi
  for message in "$@"; do git -C "$repo" commit -q --allow-empty -m "$message"; done
  if said=$(cd "$repo" && env -u GITHUB_OUTPUT bash "$script" 2>/dev/null); then
    if grep -qx 'skip=true' <<< "$said"; then got=skip
    else
      got=$(sed -n 's/^version=//p' <<< "$said")
      [ "$(sed -n 's/^tag=//p' <<< "$said")" = "v$got" ] || got="$got, tagged otherwise"
      if grep -qx 'prerelease=true' <<< "$said"; then got="$got pre"; fi
    fi
  else got=stop; fi
  if [ "$got" != "$wanted" ]; then
    echo "after $tag, \`$*\` gave \`$got\`, not \`$wanted\`" > "$repo.bad"
  fi
}

release=$'🐸 Kermitted chore: the first stable release\n\nWhat it promises is in docs/promises.md.\n\nRelease-As: 0.1.0\nCo-Authored-By: Someone <s@example.test>'
try none "0.0.1 pre" "feat: a"
try v0.0.66 "0.0.67 pre" "🐸 Kermitted feat: a"
try v0.0.66 "0.0.67 pre" "feat!: a"
try v0.0.66 "0.0.67 pre" "docs: say what \`Release-As: 0.1.0\` does"
try v0.0.67 "0.1.0" "$release"
try v0.0.67 "0.1.0" "fix: b" "$release" "docs: c"
try v0.0.67 "0.1.0" "$release" "$release"
try v0.1.0 skip
# A dependency's update alone is no stable release, and goes out with the next one (decision 0112).
try v0.0.67 "0.0.68 pre" "🐸 Kermitted chore: Bump the cargo group with 2 updates"
try v0.1.0 skip "🐸 Kermitted chore: Bump the cargo group with 2 updates"
try v0.1.0 skip "chore(deps): a" "🐸 Kermitted chore: b"
try v1.2.3 skip "chore: a"
try v0.1.0 "0.1.1" "chore: a" "fix: b"
try v0.1.0 "0.1.1" "chore: a" "docs: b"
try v0.1.0 "0.2.0" "chore!: a"
try v0.1.0 "0.2.0" $'chore: a\n\nBREAKING CHANGE: b'
try v0.0.67 "0.1.0" $'chore: a\n\nRelease-As: 0.1.0'
try v0.1.0 "0.1.5" $'chore: a\n\nRelease-As: 0.1.5'
try v0.1.0 "0.1.1" "🐸 Kermitted fix: a"
try v0.1.0 "0.1.1" "docs: a"
try v0.1.9 "0.1.10" "fix: a" "🐸 Kermitted feat: b"
try v0.1.9 "0.2.0" "feat: a" "🐸 Kermitted feat!: b"
try v0.1.9 "0.2.0" $'feat(std): a\n\nBREAKING CHANGE: b'
try v1.2.3 "1.3.0" "feat: a"
try v1.2.3 "1.2.4" "fix: a"
try v1.2.3 "2.0.0" "feat!: a"
try v0.1.9 "0.2.0" "fix!: a"
try v0.1.9 "0.1.10" "fix: a"
try v0.9.9 "1.0.0" $'feat: a\n\nRelease-As: 1.0.0'
try v0.1.0 stop "$release"
try v0.2.0 stop "$release"
# The newest says it, so a wrong one is put right by the next commit.
try v0.0.67 "0.2.0" "$release" $'fix: b\n\nRelease-As: 0.2.0'
try v0.0.67 "0.1.0" $'fix: b\n\nRelease-As: 0.0.1' "$release"
try v0.0.67 "0.1.0" $'fix: b\n\nRelease-As: 0.1' "$release" "docs: c"
try v0.0.67 stop "$release" $'fix: b\n\nRelease-As: 0.1'
try v0.0.67 stop $'fix: b\n\nRelease-As: 0.1.0\nRelease-As: 0.2.0'
# Written about, neither counts.
try v0.0.67 "0.0.68 pre" $'docs: naming a release\n\nEnd it with:\n\nRelease-As: 0.1.0\n\nand it is made.'
try v0.0.67 "0.0.68 pre" $'docs: naming a release\n\n```text\nRelease-As: 0.1.0\n```\n\nCo-Authored-By: Someone <s@example.test>'
try v0.1.9 "0.1.10" $'docs: a\n\nBREAKING CHANGE: is a line that says so.\n\nIt goes last.'
try v0.1.9 "0.2.0" $'feat(std): a\n\nWhy.\n\nBREAKING CHANGE: b\nCo-Authored-By: Someone <s@example.test>' "docs: c"
for wrong in v0.1.0 0.1 0.1.0-rc.1 01.1.0 '0.1.0; echo x' '$(id)' ''; do try v0.0.67 stop $'fix: b\n\nRelease-As: '"$wrong"; done

# notes <the notes' lines, joined by "; "> <commit message>... `OLD` in a message is the commit two before it.
notes() {
  count=$((count + 1))
  noted "$work/$count" "$@" &
}
noted() {
  local repo=$1 wanted=$2 got
  shift 2
  git init -q "$repo"
  git -C "$repo" commit -q --allow-empty -m "fix: before"
  git -C "$repo" commit -q --allow-empty -m "first"
  git -C "$repo" tag v0.1.0
  for message in "$@"; do
    git -C "$repo" commit -q --allow-empty -m "${message//OLD/$(git -C "$repo" rev-parse --short=9 HEAD~1)}"
  done
  (cd "$repo" && env -u GITHUB_OUTPUT bash "$script" > /dev/null 2>&1) || true
  got=$(sed -n 's/^- //p' "$repo/release-notes.md" 2>/dev/null | paste -sd ';' - | sed 's/;/; /g')
  if [ "$got" != "$wanted" ]; then echo "the notes of \`$*\` say \`$got\`, not \`$wanted\`" > "$repo.bad"; fi
}
notes "b; a" "fix: a" "🐸 Kermitted fix: b"
# What was replaced before it was ever released isn't told of.
notes "c; b" "🐸 Kermitted fix: a is an error" "fix: b" $'fix: c\n\nWhy.\n\nReplaces: OLD\nCo-Authored-By: Someone <s@example.test>'
notes "c; b; a" "fix: a" "fix: b" $'fix: c\n\nReplaces: OLD\n\nis only written about.'
# Released already, no commit, or no commit's name: nothing is left out, and the release goes on.
notes "a" $'fix: a\n\nReplaces: OLD'
notes "b; a" "fix: a" $'fix: b\n\nReplaces: 0123456789'
notes "b; a" "fix: a" $'fix: b\n\nReplaces: .*'
# A break says what to write instead: the paragraph that begins with it, and no trailer.
breaks() {
  count=$((count + 1))
  broken "$work/$count" "$@" &
}
broken() {
  local repo=$1 wanted=$2 got
  shift 2
  git init -q "$repo"
  git -C "$repo" commit -q --allow-empty -m "first"
  git -C "$repo" tag v0.1.0
  for message in "$@"; do git -C "$repo" commit -q --allow-empty -m "$message"; done
  (cd "$repo" && env -u GITHUB_OUTPUT bash "$script" > /dev/null 2>&1) || true
  got=$(sed -n '/^### Breaking changes$/,/^### /p' "$repo/release-notes.md" 2>/dev/null | grep -E '^(-|  )' || true)
  if [ "$got" != "$wanted" ]; then echo "the breaks of \`$*\` are \`$got\`, not \`$wanted\`" > "$repo.bad"; fi
}
breaks "" "feat: a" $'fix: b\n\nWhy.'
breaks "- a" "🐸 Kermitted feat!: a" "fix: b"
breaks $'- a\n  Write `x`, where it was `y`.' $'🐸 Kermitted feat!: a\n\nWhy.\n\nBREAKING CHANGE: write `x`,\nwhere it was `y`.\n\nCo-Authored-By: Someone <s@example.test>'
breaks $'- a\n  Write `x`.' $'feat(core)!: a\n\nBREAKING CHANGE: write `x`.\nCo-Authored-By: Someone <s@example.test>'
breaks "- a" $'feat!: a\n\nA line with\nBREAKING CHANGE: in it is only written about.'

wait
if compgen -G "$work/*.bad" > /dev/null; then
  cat "$work"/*.bad
  exit 1
fi
echo "next-version: $count cases passed"
