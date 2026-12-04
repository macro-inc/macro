---
pr: 7884
title: "fix(web): stop display-name refetch loop after a failed batch"
date: 2026-10-11
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/user/displayName-failure.test.ts"
  - "apps/web/src/lib/core/user/displayName.ts"
severity: user-facing
source: backfilled
---

# fix(web): stop display-name refetch loop after a failed batch

[#7884](https://github.com/macro-inc/macro/pull/7884), merged 2026-10-11.

## Symptom

_not recorded_

## Root cause

The auth layer behaves correctly. `fetchWithToken` refreshes once, gets a definitive rejection, latches it, and returns `UNAUTHORIZED`. Query-level retries already stop on `UNAUTHORIZED`, so other queries go quiet.

The legacy display-name store in `core/user/displayName.ts` is different. Since #5772, it writes every failed id back with `_createdAt: new Date(0)`, which is already expired. `getDisplayName()` runs inside tracked scopes (JSX labels and memos) and tracks that store entry, so the following happens:

1. The failure write re-runs each rendered label.
2. `ensureUserNameItem` sees an expired entry.
3. It queues the same request, which fires after the 10ms debounce.
4. The request gets a 401, and the cycle repeats.

The loop lasts as long as the label stays mounted and the session stays dead. Chrome clamps timers in hidden tabs to 1s, which gives the exact 60/min seen in Datadog.

## Fix

Backdate failed entries so they expire **30s** after the failure, not before they're written. A later access still retries, so labels don't stick on the email fallback (the original intent of #5772). The write no longer re-triggers itself.

`profilePicture.ts` has the same `new Date(0)` pattern, but it reads its store untracked at hook-call time and only shows about 35 401s/day, so this PR leaves it alone.

## How it was found

_not recorded_

## Prevention

- New `apps/web/src/lib/core/user/displayName-failure.test.ts` renders `getDisplayName` in a tracked scope against a mocked 401:
  - On unmodified `main` it fails: **30,000 requests in 5 simulated minutes** (one per 10ms debounce tick).
  - With the fix: 1 request, the label shows the email fallback, no refetch on an access within the cooldown, and a retry (which then resolves the name) on an access after it.
- 38 test files that touch display names: 37 pass. `use-event-editor.test.ts` fails identically on `main` without this change (calendar schedule assertion, unrelated).
- `bun run type-check` (apps/web), `biome check`, and `just check` pass. `just check`'s only warning is about the existing service-client import in `displayName.ts`.

Tabs already open on old bundles keep looping until they reload. Datadog volume should drop as those tabs refresh after this deploys.


<div><a href="https://cursor.com/agents/bc-3dd8e365-73e3-5987-b0bc-a517460f872e?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-3dd8e365-73e3-5987-b0bc-a517460f872e&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
