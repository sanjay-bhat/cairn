#!/usr/bin/env bash
# Runs the same checks as CI (.github/workflows/ci.yml); run it by hand any time.
#
#   bash scripts/check.sh          everything the parts of CI's `compiler` check run, and the editors
#   bash scripts/check.sh --quick  what the pre-push hook runs: formatting, lints, the
#                                  compiler's and the CLI's own tests, the corpus, and the
#                                  checks of the docs, the journal and the histories
#
# Pushing runs the quick one; CI runs the whole of this, the hosts and the fuzzer on every
# push, on GitHub's machines, so a laptop doesn't run it all twice (the maintainer's choice,
# 12 December 2026: it ran hot). On a laptop, cargo is held to four jobs.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
quick=0
[ "${1:-}" = "--quick" ] && quick=1
if [ -z "${CI:-}" ]; then
  export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}" RUST_TEST_THREADS="${RUST_TEST_THREADS:-4}"
fi
# The commit and the tree as they were at the start, for the note left at the end.
start_head=$(git rev-parse HEAD)
start_tree=$(git status --porcelain)
# Forget any note an earlier check left: if this one fails, none may stand for this commit.
# The quick check's note is its own; the full one's stands for both.
git_dir=$(git rev-parse --git-dir)
stamp="$git_dir/cairn-check-passed"
quick_stamp="$git_dir/cairn-quick-check-passed"
rm -f "$quick_stamp"
[ "$quick" -eq 0 ] && rm -f "$stamp"

step() { printf '\n\033[1m%s\033[0m\n' "$1"; }

# Everything passed: if the tree was clean, at the same commit, from start to end, the
# checks ran on exactly that commit. Note it, so the pre-push hook needn't run them again
# for the same commit (.githooks/pre-push). Any other state leaves no note.
note_passed() {
  if [ -z "$start_tree" ] && [ -z "$(git status --porcelain)" ] \
     && [ "$(git rev-parse HEAD)" = "$start_head" ]; then
    echo "$start_head" > "$quick_stamp"
    [ "$quick" -eq 0 ] && echo "$start_head" > "$stamp"
  fi
  return 0
}

examples_listed() {
  local missing=0
  for f in examples/*.crn examples/*/; do
    grep -q "$(basename "$f")" spec/README.md || { echo "not in spec/README.md: $f"; missing=1; }
  done
  [ "$missing" -eq 0 ] && echo "ok"
  return "$missing"
}

if [ "$quick" -eq 1 ]; then
  step "Formatting (cargo fmt)"
  cargo fmt --all --check

  step "Lints (cargo clippy)"
  cargo clippy --all-targets --locked -- -D warnings

  step "The compiler's own tests, the corpus, the library's rules, the examples, and the CLI's own tests (cargo test)"
  cargo test --locked --quiet -p cairn-compiler --lib --test corpus --test stdlib --test examples
  cargo test --locked --quiet -p cairn --bin cairn

  step "Every code block in the spec, the guide and the primer checks (scripts/check-spec-code.py)"
  cargo build --quiet --locked -p cairn
  python3 scripts/check-spec-code.py target/debug/cairn

  step "The standard library's page is what its source says (scripts/std_reference.py --check)"
  python3 scripts/std_reference.py --check

  step "The histories are current with the decision records (scripts/history_site.py --check)"
  python3 scripts/history_site.py --check

  step "The journal has an entry for work on the compiler, the spec or the decisions (scripts/check-journal.py)"
  python3 scripts/check-journal.py

  step "Every finished phase from 4 on has its security audit and readiness score (scripts/check-audits.py)"
  python3 scripts/check-audits.py

  step "Every example is listed in spec/README.md"
  examples_listed

  printf '\nThe quick check passed. CI runs everything else, and the fuzzer, on the push.\n'
  note_passed
  exit 0
fi

step "Formatting (cargo fmt)"
cargo fmt --all --check

step "Lints (cargo clippy)"
cargo clippy --all-targets --locked -- -D warnings

step "The film recommender, a repository of its own (scripts/fetch-films.sh)"
bash scripts/fetch-films.sh

step "Tests (cargo test)"
cargo test --locked --quiet

step "The database's two halves against the real SQLite (scripts/test-sql.mjs, scripts/test-db.mjs, scripts/test-owners.mjs)"
if command -v node >/dev/null; then
  cargo build --quiet --locked -p cairn-compiler --example sql_check
  # Other queries each time; the seed is printed, and the same one makes them again.
  seed="${CAIRN_SQL_SEED:-$(( $(date +%s) % 100000 ))}"
  echo "seed $seed"
  node scripts/test-sql.mjs --seed "$seed" | tail -3
  node scripts/test-db.mjs | tail -1
  node scripts/test-owners.mjs --seed "$seed" --count 15000 | tail -1
  # Files, held to the folders a run was granted (decision 0132).
  node scripts/test-files.mjs | tail -1
else
  echo "skipped: Node isn't installed"
fi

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

step "The standard library's page is what its source says (scripts/std_reference.py --check)"
python3 scripts/std_reference.py --check

step "The histories are current with the decision records (scripts/history_site.py --check)"
python3 scripts/history_site.py --check

step "Every code block in the spec, the guide and the primer checks (scripts/check-spec-code.py)"
python3 scripts/check-spec-code.py target/debug/cairn

step "Programs of older releases build, and do what they did (scripts/test-older-programs.mjs)"
if command -v node > /dev/null; then
  node scripts/test-older-programs.mjs
else
  echo "skipped: Node isn't installed"
fi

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
  node scripts/test-model-habits.mjs --cairn target/debug/cairn
else
  echo "skipped: Node isn't installed"
fi

step "The pages that install Cairn name the newest release (scripts/check-install-version.py)"
python3 scripts/check-install-version.py

step "The version a release gets (scripts/test-next-version.sh)"
bash scripts/test-next-version.sh

step "The GitHub Action's reports (scripts/test-action.mjs)"
if command -v node >/dev/null; then
  node scripts/test-action.mjs --cairn target/debug/cairn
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
target/debug/cairn test $(find examples -maxdepth 1 -name '[0-9]*') tests/corpus/run | tail -1

step "The example's evals pass, on the answers recorded with them (cairn eval)"
target/debug/cairn eval examples/10-ai-eval.crn | tail -1

step "The examples and the corpus are formatted (cairn fmt --check)"
# The benchmark's kept attacks are left as a review wrote them: their layout can be the attack.
target/debug/cairn fmt --check examples apps tests/corpus/run site $(find bench -name '*.crn' -not -path '*/attacks/*' | sort) | tail -1

step "Every example is listed in spec/README.md"
examples_listed

note_passed
