# Stacked pull requests

A **stack** is a chain of pull requests where each one's base is the branch of the one below it, and only the bottom one targets `main`. Pull requests are squash-merged, so `main` never contains a stacked branch's own commits: every move of the stack is a rebase, and every rebase names the **old tip** it drops.

`<top>` is the branch of the highest pull request of the stack. Run every rebase from a clean working tree; the git stash is shared by every worktree, so set work aside with a WIP commit.

## Restack after a change to a lower branch

A fix committed on a lower branch (a review fix, say) is carried up the whole stack by one rebase of the top branch. `--update-refs` moves every branch between them too:

```bash
git switch <top>
git rebase --update-refs <lower-branch>
```

Resolve each conflict in the commit that stops, test, then `git rebase --continue`. The stack is restacked when `git log --oneline origin/main..<top>` lists each branch's commits once, in stack order.

Push every moved branch at once, each guarded by the remote tip you last fetched:

```bash
git push --atomic origin \
  --force-with-lease=<branch>:<remote-sha> <branch> ...   # one pair per moved branch
```

## Merge a stack

Merge from the bottom, one pull request at a time. For each one:

1. **Squash-merge** it, pinned to the commit CI tested. The subject is the pull request title with its number; the body is written like a commit body (what changed for the user, `BREAKING CHANGE:` when there is one, `Closes #<issue>.`, the `Assisted-by` trailer):

   ```bash
   gh pr merge <n> --squash --match-head-commit "$(git rev-parse <branch>)" \
     --subject "<title> (#<n>)" --body-file <file>
   ```

2. **Move the rest of the stack onto `main`.** The merged branch was not rebased, so its name is the old tip to drop:

   ```bash
   git fetch origin
   tree=$(git rev-parse <next-branch>^{tree})
   git rebase --update-refs --onto origin/main <merged-branch> <top>
   ```

3. **Check the content is unchanged:** `git rev-parse <next-branch>^{tree}` equals `$tree`. It does whenever `main` received nothing but the merged pull request, and then CI already tested this exact tree. Otherwise wait for CI on the pushed branch before merging it.

4. **Push the moved branches** (as in the restack section), then **point the next pull request at `main`**. `gh pr edit --base` fails with `gh` 2.46 (see `issue-tracker.md`, **Edit a pull request**):

   ```bash
   gh api -X PATCH repos/<owner>/<repo>/pulls/<next-n> -f base=main
   ```

The stack is merged when every pull request shows `MERGED` and `git diff origin/main <old-top-tip>` is empty. The issues close through the `Closes #<n>` of each pull request body; close the parent issue once its last sub-issue is closed.
