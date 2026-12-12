#!/usr/bin/env bash
# PreToolUse hook for Bash: refuse `git stash` commands that change the stash.
#
# The stash belongs to the repository, so every worktree and every agent session shares it:
# a `pop` or `drop` in one session can take another session's work. Reading it (`list`,
# `show`) stays allowed.
set -euo pipefail

command=$(jq -r '.tool_input.command // empty')

# `git stash` where a command starts (line start, or after `;`, `&`, `|`, `(`), also with
# options before the subcommand (`git -C dir stash`), unless the subcommand only reads.
# Text that merely quotes it, such as a commit message, is not a command.
if grep -qP '(^|[;&|(])\s*git(\s+-\S+(\s+[^-\s;&|]\S*)?)*\s+stash\b(?!\s+(list|show)\b)' <<<"$command"; then
  cat >&2 <<'MSG'
Refused: the git stash is shared by every worktree and agent session of this repository.
Set work aside with a WIP commit on your own branch instead:
  git commit -am "wip: <what>"     # set aside (add -A first for new files)
  git reset --soft HEAD~1          # take it back
`git stash list` and `git stash show` stay allowed.
MSG
  exit 2
fi
