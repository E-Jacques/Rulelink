#!/usr/bin/env bash
# The checks a change must pass before it is handed back: run by the Stop hook of cloud
# sessions (.claude/hooks/on-stop.sh) and by the `check` job in CI.
#
# Needs only cargo, so it runs from a fresh clone on Ubuntu without moon. It is a fast subset
# of `moon ci`: CI also runs `moon ci`, cargo-deny, the site and the 3-OS e2e matrix.
# Exits non-zero on the first failure.
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n==> %s\n' "$*"; }

step "format"
cargo fmt --all --check

step "clippy"
cargo clippy --quiet --workspace --all-targets -- -D warnings

step "tests"
cargo test --quiet --workspace

step "architecture, schemas and documentation"
cargo xtask arch
cargo xtask schemas --check
cargo xtask docs-check

# Acceptance tests of the task at hand, approved before any code changed. Each is a script
# that exits non-zero while the task is not done.
shopt -s nullglob
for t in tests/acceptance/*.sh; do
  step "acceptance: $t"
  bash "$t"
done

printf '\nAll checks passed.\n'
