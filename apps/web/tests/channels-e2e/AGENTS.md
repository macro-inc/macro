# apps/web/tests/channels-e2e

End-to-end suite for channels: the built web app in Chromium against a whole
local stack, four seeded people per parallel worker, each in its own browser
profile. [README.md](README.md) covers running and extending it. Unit and
component tests of channel code live beside it in `src/features/channel`.

## Start here

- `harness/fixtures.ts`: the fixtures every test gets.
- `harness/channel.ts`: the page object for an open channel.
- `ledger/inventory.tsv`: what channels do and which tests cover it.
- `fuzz/README.md`: the fuzzer that compares the builds with and without
  `VITE_ENABLE_CHANNEL_LOCAL_SYNC`.

## Gotchas

- Assert only what is on screen. A test that reads a request, a cache, or app
  state stops holding when message storage or sync changes.
- Never write a person's email address or id in a test; take people from the
  `people` fixture, since each worker has its own.
- The message list is virtualised: rows outside the window aren't in the DOM,
  and a row is drawn a moment before its text.
- Rows left by earlier runs (DMs last for the stack's life) can make a test
  pass that fails for a new account; check it with a fresh cast.
- A known defect is `knownDefect(builds)` plus a `ledger/known-defects.tsv`
  row naming the same builds, never a weakened assertion. One that shows only
  sometimes, or on one machine only, wraps its check in `failsSometimes` and
  is listed in `ledger/intermittent-defects.tsv`.
- For a change that must reach another open page live, use `arrivesLive`,
  which also requires it after a reload.
- Make bulk history in `harness/history.ts` before the run: posting hundreds
  of messages during tests stalls their authors' pages.
- A link target's mark lasts one second and toasts go; observe them first.
- ArrowUp from the composer can lose the keyboard on a busy page; reach the
  message list with Escape.
- A write in a page's first second may not send on builds that queue writes
  on the device; wait for the other person's page to show it before reloading.
- A page cut off in its first seconds says a new version is out (REC-04): use
  `goOffline`, which waits for the app's code first.
- Before trusting a finding from a long run, an old stack, or the build that
  keeps channels on the device, read [README.md § Traps](README.md#traps).

## Checks

- `just test-channels-e2e <instance>` from `apps/web` against a stack seeded
  with `seed/scenarios/channels-e2e.json`; `test-channels-e2e-with <instance>
  <ref>` runs another branch's app.
- `bun tests/channels-e2e/ledger/check.ts` whenever the set of tests changes.
- CI runs `channels_e2e.yml` on `main`, nightly, and by hand; not in PR CI.
