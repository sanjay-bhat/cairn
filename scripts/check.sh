#!/usr/bin/env bash
# Runs the same checks as CI (.github/workflows/ci.yml). Used by the pre-push hook; run it by hand any time.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# The commit and the tree as they were at the start, for the note left at the end.
start_head=$(git rev-parse HEAD)
start_tree=$(git status --porcelain)
# Forget any note an earlier check left: if this one fails, none may stand for this commit.
stamp="$(git rev-parse --git-dir)/cairn-check-passed"
rm -f "$stamp"

step() { printf '\n\033[1m%s\033[0m\n' "$1"; }

step "Formatting (cargo fmt)"
cargo fmt --all --check

step "Lints (cargo clippy)"
cargo clippy --all-targets --locked -- -D warnings

step "Tests (cargo test)"
cargo test --locked --quiet

# Building the site also runs the benchmarks (scripts/bench.mjs), which checks that the
# Cairn, TypeScript and Rust versions of each agree. The 10% guard against the last
# release runs in CI, where that release's compiler is at hand.
step "The website builds (scripts/build-site.py)"
cargo build --quiet --locked -p cairn
python3 scripts/build-site.py --cairn target/debug/cairn --out target/site

step "The home page keeps to its word budget (scripts/check-words.py)"
python3 scripts/check-words.py target/site/index.html

step "The playground's compiler works (scripts/test-playground.mjs)"
if command -v node >/dev/null; then
  node scripts/test-playground.mjs target/site
else
  echo "skipped: Node isn't installed"
fi

step "The histories are current with the decision records (scripts/history_site.py --check)"
python3 scripts/history_site.py --check

step "The journal has an entry for work on the compiler, the spec or the decisions (scripts/check-journal.py)"
python3 scripts/check-journal.py

step "Every finished phase from 4 on has its security audit and readiness score (scripts/check-audits.py)"
python3 scripts/check-audits.py
python3 scripts/check-audits.py --self-test

step "The History pages' search (scripts/test-history.mjs)"
if command -v node >/dev/null; then
  node scripts/test-history.mjs target/site
else
  echo "skipped: Node isn't installed"
fi

step "The model benchmark's results page (scripts/test-models-site.py)"
python3 scripts/test-models-site.py

step "The model benchmark's tasks and harness (scripts/test-bench-models.mjs)"
if command -v node >/dev/null; then
  node scripts/test-bench-models.mjs --cairn target/debug/cairn | tail -1
else
  echo "skipped: Node isn't installed"
fi

step "The GitHub Action's reports (scripts/test-action.mjs)"
if command -v node >/dev/null; then
  node scripts/test-action.mjs
else
  echo "skipped: Node isn't installed"
fi

step "The home page's real sky (scripts/test-sky.mjs)"
if command -v node >/dev/null; then
  node scripts/test-sky.mjs | tail -1
else
  echo "skipped: Node isn't installed"
fi

step "The editor grammars and packages (editors/)"
# The grammar tests need Node and `npm install` in editors/; the editors themselves are
# run where they're installed, and all of them in CI.
if command -v node >/dev/null && [ -d editors/node_modules ]; then
  node editors/build.mjs --check
  (cd editors && npm test --silent)
  node editors/test/editors.test.mjs
else
  echo "skipped: run \`npm install\` in editors/ first"
fi

step "The examples' tests pass (cairn test)"
target/debug/cairn test examples tests/corpus/run | tail -1

step "The examples and the corpus are formatted (cairn fmt --check)"
target/debug/cairn fmt --check examples apps tests/corpus/run site bench | tail -1

step "Every example is listed in spec/README.md"
missing=0
for f in examples/*.crn examples/*/; do
  grep -q "$(basename "$f")" spec/README.md || { echo "not in spec/README.md: $f"; missing=1; }
done
[ "$missing" -eq 0 ] && echo "ok"

# Everything passed. If the tree was clean, at the same commit, from start to end, the
# checks ran on exactly that commit: note it, so the pre-push hook needn't run them all
# again for the same commit (.githooks/pre-push). Any other state leaves no note.
if [ "$missing" -eq 0 ] && [ -z "$start_tree" ] && [ -z "$(git status --porcelain)" ] \
   && [ "$(git rev-parse HEAD)" = "$start_head" ]; then
  echo "$start_head" > "$stamp"
fi
exit "$missing"
