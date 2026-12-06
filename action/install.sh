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
  tag=$VERSION
  if [ "$tag" = latest ]; then
    tag=$(gh release view --repo "$repo" --json tagName --jq .tagName)
  fi
  case "$tag" in v[0-9]*) ;; *) echo "::error::\`version\` is a release such as v0.0.49, or latest; got \`$tag\`."; exit 1 ;; esac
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
