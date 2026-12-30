---
name: not-found-is-a-claim
description: Before a page or document reports an absence: we found none, no data, no answer, no movement, not reviewed.
---

# Seeing no movement is not "safe"

A still map, a hole in the data or a method that could not measure must never
read as good news.

## In this repository

- A span with no movement says it does not clearly exceed the margin and that this does
  not mean the ground is still (`spanStill` in `web/src/text.ts`).
- The page says it cannot tell whether a place is safe (`nearText`, `limits`).
- Pixels that cannot be resolved are "no se sabe", not zero (`README.md`,
  `crates/unwrap`).
- A sudden step between passes can look small or reversed
  (`docs/sudden-steps.md`).

## Before writing that something was not found

1. Check that the search could work: the file opens, it has text, and something
   you know is there is found.
2. Search every source already cited, under every name.
3. Say what was searched and when. A link that does not open is "not checked",
   never "not found".
