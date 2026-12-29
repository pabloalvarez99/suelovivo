---
name: test-on-github
description: Where to run the checks. Use when deciding what to run locally, or when a check is green on your machine and red on GitHub.
---

# Test on GitHub

The answer that counts is the `gate` check on your exact commit.

## Locally: what you are changing

| Changed | Run |
|---|---|
| Rust | `cargo test --locked -p <crate>` |
| Radar chain | `./ci.sh radar` (slow) |
| Web logic | `./ci.sh web` |
| The built page | `./ci.sh browser` |
| Same result on every machine | `./ci.sh determinism` |
| Gate scripts | `python3 -B -m unittest discover -s scripts -p 'test_*.py'` |

Browser checks need Chromium or Chrome; `CHROME` sets its path
(`web/test/browser/page.test.mjs`).

## Everything: open a pull request

A draft is fine. `.github/workflows/gate.yml` runs the parts side by side and
then `gate`. GitHub may hold a first contribution's run until a maintainer
approves it.

## When it is red

1. Open the failed job and read its first failure.
2. A red `gate` with green parts means a count, a file or a part is missing:
   see the `add-a-test` skill.
3. Reproduce just that part, fix, push once. A newer push cancels the older run
   of the same branch, so do not push to "retry".
4. Green locally, red there: compare versions (`rust-toolchain.toml`, Node 22)
   and fonts. A narrow system font can hide an overflow.

## Watch for

- `./ci.sh <part>` empties `target/gate-report.txt` first, so
  `./scripts/gate.py check` only makes sense after a whole `./ci.sh`.
- Never make a check pass by skipping it.
