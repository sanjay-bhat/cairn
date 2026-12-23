#!/usr/bin/env bash
# Puts a cairn binary on the runner: the one given, or a release, checked against the
# release's own SHA256SUMS before it is run.
set -euo pipefail
if [ -n "${GIVEN:-}" ]; then
  cairn=$(cd "$(dirname "$GIVEN")" && pwd)/$(basename "$GIVEN")
else
  case "${RUNNER_OS}-${RUNNER_ARCH}" in
    Linux-X64) name=linux-x64 ;;
    macOS-ARM64) name=macos-arm64 ;;
    macOS-X64) name=macos-x64 ;;
    *) echo "::error::The Cairn action runs on Linux x64 and macOS; this runner is ${RUNNER_OS} ${RUNNER_ARCH}."; exit 1 ;;
  esac
  repo=sanjay-bhat/cairn
  # Decision 0107: an Action pinned to a release runs that release's compiler. Pinned to a
  # commit, it is the release made from that commit; `v*` tags can't be moved or deleted.
  tag=${VERSION:-}
  ref=${ACTION_REF:-}
  # The runner has left it out for some actions made of steps. The folder it unpacked this
  # one in is named for it: `_actions/sanjay-bhat/cairn/v0.0.68/action`.
  if [ -z "$ref" ] && [[ "${GITHUB_ACTION_PATH:-}" =~ /_actions/[^/]+/[^/]+/(.+)/action/?$ ]]; then
    ref=${BASH_REMATCH[1]}
  fi
  if [ -z "$tag" ]; then
    if [[ "$ref" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
      tag=$ref
    elif [[ "$ref" =~ ^[0-9a-fA-F]{40}$ ]]; then
      ref=$(tr A-F a-f <<< "$ref")
      tag=$(gh api --paginate "repos/$repo/git/matching-refs/tags/v" --jq ".[] | select(.object.sha == \"$ref\") | .ref | ltrimstr(\"refs/tags/\")" | head -n 1)
      if [ -z "$tag" ]; then
        echo "::error::The Cairn action is pinned to $ref, which no release was made from. Pin it to a release's commit or tag, or name the release with \`version\`."
        exit 1
      fi
    elif [[ "$ref" =~ ^v?[0-9]+(\.[0-9]+)*$ ]]; then
      echo "::error::The Cairn action is pinned to $ref, which is no release. Pin it to a whole one, such as v0.0.68, or name the release with \`version\`."
      exit 1
    else
      echo "::notice::The Cairn action isn't pinned to a release, so it uses the latest one. Pin it, as in \`sanjay-bhat/cairn/action@v0.0.68\`, to have the same compiler every time."
      tag=latest
    fi
  fi
  if [ "$tag" = latest ]; then
    tag=$(gh release view --repo "$repo" --json tagName --jq .tagName)
  fi
  case "$tag" in v[0-9]*) ;; *) echo "::error::\`version\` is a release such as v0.0.68, or latest; got \`$tag\`."; exit 1 ;; esac
  dir="$RUNNER_TEMP/cairn-download"
  mkdir -p "$dir"
  archive="cairn-$tag-$name.tar.gz"
  gh release download "$tag" --repo "$repo" --pattern "$archive" --pattern SHA256SUMS --dir "$dir" --clobber
  (
    cd "$dir"
    grep " $archive\$" SHA256SUMS > wanted
    if command -v sha256sum > /dev/null; then sha256sum -c wanted; else shasum -a 256 -c wanted; fi
    tar xzf "$archive"
  )
  cairn="$dir/cairn-$tag-$name/cairn"
fi
"$cairn" --version
echo "CAIRN=$cairn" >> "$GITHUB_ENV"
