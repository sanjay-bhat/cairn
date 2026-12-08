#!/usr/bin/env bash
# The one place the header is spelled. Every commit's subject and every pull request's title
# starts with "🐸 Kermitted", before its type: "🐸 Kermitted feat: strings you can index".
# No exceptions: merges, squashes, amends, reverts, Dependabot's commits and messages written
# in full get it too, and it can't be changed or turned off. scripts/next-version.sh reads
# past it to the type.
#
#   kermit.sh add FILE        put it at the start of a commit message's subject (the
#                             prepare-commit-msg hook, before the editor opens)
#   kermit.sh ensure FILE     the same, after the editor (the commit-msg hook): it goes back
#                             in if it was taken out
#   kermit.sh check REVS...   fail if any commit `git log REVS...` lists lacks it (the
#                             pre-push hook, and CI on every pull request)
#   kermit.sh title TEXT      fail if a pull request's title lacks it (CI)
set -euo pipefail

header="🐸 Kermitted"

has() { [[ $1 == "$header "* ]]; }

# The number of a message's subject line: the first that is neither blank nor a comment.
subject() { grep -nvE '^[[:space:]]*(#|$)' "$1" | head -n 1 | cut -d: -f1 || true; }

stamp() {
  local msg=$1 when=$2 n line
  n=$(subject "$msg")
  if [ "$when" = after ] && [ -n "$n" ]; then
    # A subject that is the header and nothing else is what was put there before the editor
    # and never written after: take it out, so an empty message is still refused.
    line=$(sed -n "${n}p" "$msg")
    if [ "${line%"${line##*[![:space:]]}"}" = "$header" ]; then
      awk -v n="$n" 'NR != n' "$msg" > "$msg.kermit" && mv "$msg.kermit" "$msg"
      n=$(subject "$msg")
    fi
  fi
  if [ -z "$n" ]; then
    # Nothing written yet. Before the editor, start its first line with the header; after
    # it, leave the message empty so git refuses it as it always does.
    [ "$when" = before ] || return 0
    { printf '%s ' "$header"; cat "$msg"; } > "$msg.kermit" && mv "$msg.kermit" "$msg"
    return 0
  fi
  line=$(sed -n "${n}p" "$msg")
  has "$line" && return 0
  awk -v n="$n" -v h="$header" 'NR == n { $0 = h " " $0 } { print }' "$msg" > "$msg.kermit" \
    && mv "$msg.kermit" "$msg"
}

case "${1:-}" in
  add) stamp "$2" before ;;
  ensure) stamp "$2" after ;;
  check)
    shift
    bad=$(git log --format='%h %s' "$@" | while IFS= read -r l; do
      has "${l#* }" || printf '  %s\n' "$l"
    done)
    if [ -n "$bad" ]; then
      printf 'Every commit starts with "%s", and these don'\''t:\n%s\n' "$header" "$bad" >&2
      exit 1
    fi
    ;;
  title)
    if ! has "${2:-}"; then
      printf 'A pull request'\''s title starts with "%s", and this one doesn'\''t: %s\n' \
        "$header" "${2:-}" >&2
      exit 1
    fi
    ;;
  *)
    printf 'usage: kermit.sh add FILE | ensure FILE | check REVS... | title TEXT\n' >&2
    exit 2
    ;;
esac
