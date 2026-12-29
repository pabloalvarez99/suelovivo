---
name: linear-branch
description: Prepare a change as a straight line of commits on top of main. Use before opening a pull request, or when main has moved under your branch.
---

# A linear branch

Goal: the commit that passed the checks is the commit that lands on `main`.

## Steps

1. `git fetch origin && git rebase origin/main`. Rebase, do not merge `main`
   into your branch.
2. One subject per branch. Split unrelated work.
3. `git log --oneline origin/main..HEAD`: only your commits.
   `git log --merges origin/main..HEAD`: nothing.
4. `git diff --stat origin/main`: no build output or generated files
   (`.gitignore`).
5. Changed a dependency? `python3 -I scripts/third_party.py`. New data gets its
   row in `DATA.md`.

Then open the pull request and wait for the `gate` check on the last commit. If
you rebase again the commit changes: wait for `gate` again.

## Keep on their own, and say so in the pull request

Changes to `.github/`, `ci.sh`, `scripts/gate.py`, `gate-*.json`, `gate-parts.txt`, `web/protected-texts.json` or
`web/test/browser/page.test.mjs`.

## Watch for

- `scripts/gate.py` and `scripts/test_gate.py` are copies.
  The `gate` job compares them byte for byte with the abrigo repository at the
  commit in `scripts/gate-source`: do not edit them here.

## Backed by

- `.github/workflows/gate.yml`: runs on pull requests; its last job is `gate`.
- `scripts/gate-source`, `.gitignore`, `DATA.md`, `scripts/third_party.py`.

Rebasing instead of merging is a convention; no file enforces it, and older
history does contain merges.
