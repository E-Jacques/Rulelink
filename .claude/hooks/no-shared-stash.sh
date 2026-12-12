#!/usr/bin/env bash
# PreToolUse hook for Bash: refuse `git stash` commands that change the stash.
#
# The stash belongs to the repository, so every worktree and every agent session shares it:
# a `pop` or `drop` in one session can take another session's work. Reading it (`list`,
# `show`) stays allowed.
#
# The hook fails closed: when it cannot check a command, it refuses it. Exit code 2 blocks the
# call and shows stderr to the agent; any other failure would let the call through.
set -uo pipefail

refuse() {
  printf '%s\n' "$@" >&2
  exit 2
}

command -v jq >/dev/null ||
  refuse "Refused: the no-shared-stash hook needs jq to read the command; install jq."
grep -qP 'x' <<<'x' 2>/dev/null ||
  refuse "Refused: the no-shared-stash hook needs a grep with -P (GNU grep); install it."
command=$(jq -r '.tool_input.command // empty') ||
  refuse "Refused: the no-shared-stash hook cannot read the tool input."

# `git`, then options and their values (`-C "my dir"`, `-c key=value`, `--no-pager`), then
# `stash`, anywhere in the command: also inside `bash -c`, `if`, `{ }` or backticks.
option='\s+-[^\s=]+(=\S+|\s+("[^"]*"|'"'"'[^'"'"']*'"'"'|[^-\s;&|)`]\S*))?'
if grep -qP "\\bgit(${option})*\\s+stash\\b(?!\\s+(list|show)\\b)" <<<"$command"; then
  refuse \
    "Refused: the git stash is shared by every worktree and agent session of this repository." \
    "Set work aside with a WIP commit on your own branch instead:" \
    '  git commit -am "wip: <what>"     # set aside (add -A first for new files)' \
    "  git reset --soft HEAD~1          # take it back" \
    "\`git stash list\` and \`git stash show\` stay allowed." \
    "Text that only quotes the command is refused too: write such a commit message to a file" \
    "with your file tool and commit with \`git commit -F <file>\`."
fi
