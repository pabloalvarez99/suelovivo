---
name: timeouts-fail
description: Write waits that fail instead of passing or hanging. Use when a check waits for a browser, a server, a page state or a job.
---

# A wait that runs out is a failure

"It did not happen in time" is never "it is fine".

## Watch for, in this repository

- `until` in `web/test/browser/page.test.mjs` fails with "never true" and the
  expression. `run` there fails when the script throws. Use them.
- `run` does not wait for a promise: an expression that returns one is a truthy
  object at once. Poll a value instead.
- The calls to the browser have no time limit of their own: a browser that stops
  answering hangs until the job limit.

## Always

- A fixed `sleep` passes or fails by the speed of the machine. Wait for a
  condition.
- Wait for something only the finished page has: a title is there from the
  start.
- A check for something **absent** passes on a page that never loaded. First
  wait for what proves it did.
- Try your wait once with a condition that never comes true: it must turn red.

## When one times out

Find out what it was waiting for before raising the limit. Do not rerun until
it passes: a check that answers differently on the same commit is a defect to
report. The job limit in `.github/workflows/gate.yml` is the last net, not the
test.
