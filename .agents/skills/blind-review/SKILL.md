---
name: blind-review
description: Review a change, or compare the model with measurements, without seeing what would bias you. Use before merging anything that changes a figure, a warning or the gate.
---

# Blind review

## Reviewing a change

1. Take only the task and the diff, in a clean checkout. No author, no branch
   name, no notes, no `Co-Authored-By` lines.
2. Do not review your own work, or your own tool's work.
3. Try to break it: missing input, "I don't know", zero tests run, a part that
   did not report, a wait that times out.
4. **A blocking finding comes with a repro**: a test or command that fails on
   that commit. For a text or a source, the exact quote plus what contradicts it.
5. No repro: report it as a doubt, not a block.
6. The author turns each accepted finding into a test that stays.

## Comparing with measurements

1. Write the rule and what would count as success first, and commit them.
2. Only then look at the measured figures.
3. Publish the result as it came, misses included, and say what it cannot show.

## Watch for

- Tuning after seeing the answer makes it no longer blind. Say so if you do.
- A test written after the fix may never have failed. Run it on the old commit.

## In this repository

- `scripts/compare_mintpy.py` scores this method and an outside one the same way.
- `scripts/test_gate.py` tries to get a green gate without the work.

The code-review steps are a convention; no file enforces them.
