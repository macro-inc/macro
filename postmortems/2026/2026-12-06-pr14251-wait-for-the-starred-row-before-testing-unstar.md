---
pr: 14251
title: "fix(email-e2e): wait for the starred row before testing unstar"
date: 2026-12-06
area: "email-e2e"
crates:
  - "web"
paths:
  - "apps/web/tests/email-e2e/ways-thread-state.spec.ts"
severity: ci
source: written
---

# fix(email-e2e): wait for the starred row before testing unstar

[#14251](https://github.com/macro-inc/macro/pull/14251).

## Symptom

The open-thread shortcut test timed out waiting for the favorites list to become empty. Across 11 main runs, 12 failed attempts left the thread starred.

## Root cause

The server could report a committed favorite before the browser finished refreshing its Favorites queries. The test pressed the shortcut again during that refresh. The favorite action ignores another toggle while the preceding action is pending.

## Fix

Return to Mail and verify that the row offers Unstar before reopening the thread and pressing the shortcut again. Focus the detail heading before each press. Wait for each shortcut's `SetFavorite` response, then check the persisted favorites once. The row gives the test a browser-visible signal between the two detail actions.

## How it was found

Every failed attempt recorded one `SetFavorite` write. The second keypress in [run 47544110965](https://github.com/macro-inc/macro/actions/runs/47544110965) overlapped the first write's Favorites refresh.
Holding that refresh reproduced the same assertion failure in one of two local main runs.

## Prevention

`ways-thread-state.spec.ts` exercises star and unstar from the open thread with browser-visible readiness between the two actions.
The revised test passed 40 attempts without retries, and the full spec passed all nine tests.

## Prior art

[#8793](https://github.com/macro-inc/macro/pull/8793) established the pending favorite action behavior. [#13575](https://github.com/macro-inc/macro/pull/13575) removed favorite success toasts where the UI already confirms the change.
