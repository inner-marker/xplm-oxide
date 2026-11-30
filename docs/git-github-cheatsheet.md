# Git & GitHub from the Terminal

A quick reference for the common day-to-day commands. Uses `git` for local work and the GitHub CLI (`gh`) for GitHub itself.

This repo: `origin` → `https://github.com/inner-marker/xplm-oxide.git`, main branch `master`, working branch `dev`.

---

## Setup (one time)

```sh
git config --global user.name "Your Name"
git config --global user.email "you@example.com"

brew install gh          # install the GitHub CLI (macOS)
gh auth login            # log in to GitHub (follow the prompts)
gh auth status           # check you're logged in
```

## Getting a repo

```sh
gh repo clone inner-marker/xplm-oxide   # or: git clone https://github.com/inner-marker/xplm-oxide.git
gh repo view --web                      # open the repo in the browser
```

## Checking status

```sh
git status               # what's changed / staged
git diff                 # unstaged changes
git diff --staged        # staged changes
git log --oneline -10    # last 10 commits
```

## Committing

```sh
git add path/to/file     # stage a file
git add -A               # stage everything
git commit -m "Message"  # commit staged changes
git commit --amend       # edit the last commit (only if not pushed yet)
```

## Branches

```sh
git branch               # list local branches
git switch dev           # change to an existing branch
git switch -c my-feature # create and switch to a new branch
git branch -d my-feature # delete a merged branch
```

## Syncing with GitHub

```sh
git fetch                     # download remote changes without merging
git pull                      # fetch + merge into the current branch
git push                      # push the current branch
git push -u origin my-feature # first push of a new branch (sets upstream)
```

## Merging and rebasing

```sh
git switch dev
git merge master         # bring master's changes into dev
git rebase master        # or: replay dev's commits on top of master
```

On conflicts: edit the files, `git add` them, then `git merge --continue` or `git rebase --continue` (or `--abort` to back out).

## Pull requests

```sh
gh pr create --base master --head dev --title "Title" --body "Description"
gh pr create --fill      # use commit messages for title/body
gh pr list               # open PRs
gh pr view 12 --web      # open PR #12 in the browser
gh pr checkout 12        # check out PR #12 locally
gh pr checks 12          # CI status
gh pr merge 12 --squash  # merge (also: --merge, --rebase)
```

## Issues

```sh
gh issue list
gh issue create --title "Bug: ..." --body "Details"
gh issue view 5
gh issue close 5
```

## Releases and tags

```sh
git tag v0.1.0
git push origin v0.1.0
gh release create v0.1.0 --generate-notes
```

## Undoing things

```sh
git restore path/to/file          # discard unstaged changes to a file
git restore --staged path/to/file # unstage a file (keeps the changes)
git stash                         # shelve uncommitted changes
git stash pop                     # bring them back
git revert <commit>               # new commit that undoes <commit> (safe for pushed history)
git reset --soft HEAD~1           # undo last commit, keep changes staged (unpushed only)
```

> Avoid `git reset --hard` and `git push --force` on shared branches — they discard work. If you must force-push your own branch, prefer `git push --force-with-lease`.
