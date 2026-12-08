# apps/web/tests/channels-e2e

End-to-end suite for channels: the built web app in Chromium against a whole
local stack, four seeded people per parallel worker. [README.md](README.md)
covers running, the harness, the ledger, and CI. Unit and component tests of
channel code live in `src/features/channel`.

## Gotchas

- Assert only what is on screen. A test that reads a request, a cache, or app
  state stops holding when message storage or sync changes.
- Never write a person's email address or id in a test; take people from the
  `people` fixture, since each worker has its own.
- The message list is virtualised: rows outside the window aren't in the DOM,
  and a row is drawn a moment before its text.
- Rows left by earlier runs (DMs last for the stack's life) can make a test
  pass that fails for a new account; check it with a fresh cast.
- Record a defect in the ledger (`knownDefect()`, `failsSometimes`,
  `arrivesLive`), never with a weakened assertion.
- Make bulk history in `harness/history.ts` before the run; posting hundreds
  of messages during tests stalls their authors' pages.
- The mark on a link's target message lasts one second; observe it first.
- ArrowUp from the composer can lose the keyboard on a busy page; reach the
  message list with Escape.
- A write in a page's first second may not send on builds that queue writes
  on the device; wait for the other person's page to show it before reloading.

## Checks

- `just test-channels-e2e <instance>` from `apps/web`, against a stack seeded
  with `seed/scenarios/channels-e2e.json`.
- `bun tests/channels-e2e/ledger/check.ts` after adding, renaming, or removing
  a test.
- Not in PR CI: run `gh workflow run channels_e2e.yml --ref <branch>` before
  merging a channels or suite change.
