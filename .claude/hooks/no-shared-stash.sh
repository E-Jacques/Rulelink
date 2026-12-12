#!/usr/bin/env bash
# PreToolUse hook for Bash: refuse commands that may change the git stash.
#
# The stash belongs to the repository, so every worktree and every agent session shares it:
# a `pop` or `drop` in one session can take another session's work. Reading it (`list`,
# `show`) stays allowed.
#
# It guards against mistakes, not against a command built to slip past it, and errs on the
# side of refusing: a command that names both `git` and `stash` is refused unless every
# `stash` is a `stash list` or `stash show`. It also fails closed: exit code 2 blocks the call
# and shows stderr to the agent, while any other failure would let the call through.
set -uo pipefail

refuse() {
  printf '%s\n' "$@" >&2
  exit 2
}

command -v jq >/dev/null ||
  refuse "Refused: the no-shared-stash hook needs jq to read the command; install jq."
command=$(jq -r '.tool_input.command // empty') ||
  refuse "Refused: the no-shared-stash hook cannot read the tool input."

# Join continued lines, and drop quotes and backslashes, so that `git \<newline> stash`,
# `git 'stash'` and `sta\sh` read as written.
text=${command//$'\\\n'/ }
text=${text//[\'\"\\]/}

# A word is not part of a longer name: `no-shared-stash.sh` and `stashes` are not `stash`.
start='(^|[^[:alnum:]_-])'
end='([^[:alnum:]_-]|$)'
[[ $text =~ ${start}git${end} ]] || exit 0
# Entry references (`stash@{1}`) only name what a subcommand acts on: the subcommand decides.
changing=$(sed -E -e 's/stash@\{[^}]*\}//g' \
  -e "s/${start}stash[[:space:]]+(list|show)${end}/\\1\\3/g" <<<"$text") ||
  refuse "Refused: the no-shared-stash hook cannot check the command."
[[ $changing =~ ${start}stash${end} ]] || exit 0

refuse \
  "Refused: the git stash is shared by every worktree and agent session of this repository." \
  "Set work aside with a WIP commit on your own branch instead:" \
  '  git commit -am "wip: <what>"     # set aside (add -A first for new files)' \
  "  git reset --soft HEAD~1          # take it back" \
  "\`git stash list\` and \`git stash show\` stay allowed." \
  "A command that only mentions the word is refused too: write a commit message that names it" \
  "to a file with your file tool and commit with \`git commit -F <file>\`; search with your" \
  "search tool rather than \`git grep\` or \`git log --grep\`."
