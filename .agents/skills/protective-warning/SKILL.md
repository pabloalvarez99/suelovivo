---
name: protective-warning
description: Add or change a text that protects people (a warning, a limit of what the page knows, where to go for help), or a default the page assumes.
---

# What protects people

`web/protected-texts.json` lists each protective text, its element, both
languages and where it belongs. `web/test/browser/page.test.mjs` fails if one is
missing, hidden, too small, low in contrast, cut off or below what it warns
about.

## Steps

1. Change the text in `web/src/text.ts` and `web/index.html`, and its row in the
   list.
2. A new kind of protection also goes in the test "the list still covers every
   kind of protection".
3. `./ci.sh browser`, after seeing it fail with the text removed.

## Rules the texts keep

- No sentence says the ground moved less than the margin it prints
  (`web/test/sentence.test.mjs`).
- A 95 % margin comes with its condition, or says it is from a simulation
  (`web/test/margin.test.mjs`).
- Every sentence that tells people what to do has its official source in
  `docs/notice-sources.md`. Nothing asks them to call, tell or ask before they
  are safe (`web/test/notices.test.mjs`).
- The main warnings are written in `web/index.html`, so they can be read before
  the script arrives. Keep it so: `web/test/static.test.mjs` holds them to the
  page's texts and `web/test/browser/page.test.mjs` looks at the page without script.

## Also

- Say what to do in words a person can follow today.
- Whatever the page assumes while something is unanswered must protect at least
  as much as "I don't know".
- Hide no warning to fix a layout. Fix the layout.
