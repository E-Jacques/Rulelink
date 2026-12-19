#!/usr/bin/env bash
# Acceptance test of issue #124: local and Remote projects behind one port in `app`.
# Fails until the issue is done. Run by scripts/check.sh; approved before any code changed.
set -uo pipefail
cd "$(dirname "$0")/../.."

# The main commit the task started from: the tests that existed there must stay as they were.
BASE=31e9ffee138201c78910b219b9de825bbc618c81
fail=0
no() { printf 'FAIL: %s\n' "$*"; fail=1; }

# 1. No match on the `Rules` enum outside workspace.rs.
hits=$(grep -rnE 'Rules::(Local|Remote)' crates --include='*.rs' | grep -v '^crates/app/src/workspace.rs:')
[ -z "$hits" ] || no "the Rules enum is still matched outside workspace.rs:"$'\n'"$hits"

# 2. `is_remote()` only in workspace.rs and for wording (the doctor command).
hits=$(grep -rn 'is_remote()' crates --include='*.rs' |
  grep -vE '^crates/(app/src/workspace\.rs|app/src/doctor\.rs|cli/src/commands/doctor\.rs):')
[ -z "$hits" ] || no "is_remote() is used outside workspace.rs and doctor:"$'\n'"$hits"

# 3. The existing tests pass unchanged: no e2e test file changed or removed, no unit test removed.
git cat-file -e "$BASE^{commit}" 2>/dev/null || git fetch -q --depth=1 origin "$BASE" ||
  no "cannot fetch the base commit $BASE to compare the tests"
if git cat-file -e "$BASE^{commit}" 2>/dev/null; then
  changed=$(git diff --name-only --diff-filter=MD "$BASE" -- tests/e2e)
  [ -z "$changed" ] || no "existing e2e test files changed or removed:"$'\n'"$changed"
  count() { grep -rE '#\[(tokio::)?test' "$@" 2>/dev/null | wc -l; }
  before=$(git grep -E '#\[(tokio::)?test' "$BASE" -- crates | wc -l)
  after=$(count crates)
  [ "$after" -ge "$before" ] || no "unit tests in crates/ went from $before to $after"
fi

# 4. The architecture document describes the port in section 5.9.
section=$(awk '/^### 5\.9 /{on=1; print; next} on && /^##/{exit} on' docs/architecture/02-sources-of-truth.md)
grep -q 'Each use case matches `Rules::Local` or `Rules::Remote`' <<<"$section" &&
  no "02-sources-of-truth.md 5.9 still says each use case matches the Rules enum"
grep -qi 'port' <<<"$section" || no "02-sources-of-truth.md 5.9 does not describe the port"

[ "$fail" = 0 ] && echo "issue #124 acceptance: passed"
exit "$fail"
