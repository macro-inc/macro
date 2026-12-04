---
pr: 10258
title: "fix(runtimes): make Approve in Pending requests respond on the first click"
date: 2026-11-10
area: "runtimes"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/runtime-sharing/browser-test/fixture.tsx"
  - "apps/web/src/features/runtime-sharing/browser-test/share.browser.e2e.ts"
  - "apps/web/src/features/runtime-sharing/browser-test/vite.config.ts"
  - "apps/web/src/features/settings/components/pending-requests-section.test.tsx"
  - "apps/web/src/features/settings/components/pending-requests-section.tsx"
severity: user-facing
source: backfilled
---

# fix(runtimes): make Approve in Pending requests respond on the first click

[#10258](https://github.com/macro-inc/macro/pull/10258), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

On dev, Eric approved Wolf's request for his machine "big-pickle" from Settings → Machines → Pending requests (he got there from the request notification, `access_requests.notification.open`). Approve did nothing until he reloaded the page about 30 s later. The server was not slow:

- Approve POST `/dss/entities/harness/{id}/access-requests/{id}/resolve`: 56 ms in the browser, 20 ms on the server (trace `8eedd9f6c299cb49516fb4f80eb433dd`, server span `2720394304230807404`, notify and connection-gateway fan-out run after the response). Server p50 14 ms, p95 17 ms over the last 14 days (n=4, all dev). No 503s from cloud-storage-service in that hour.
- Eric's first tab (`frontend_instance_id` 72fb7236…) sat on Settings from 22:33:00 to 22:33:29 re-reading the machine's access-request state over and over, and **never sent a resolve POST**. He reloaded (instance 764426ba…), the state was re-read at 31.5, 32.0, 32.6 and 33.4 s, and the click landed at 22:33:34.

The cause is a remount loop in Pending requests. `pendingRuntimeRequests` builds fresh `{ harness, request }` objects on every query tick, and `<For>` keys rows by object, so each tick remounted every row. Each remounted row opens a new sharing source whose state query refetches on mount (`read: 'mount'`), and that fetch ticks the queries again. The Approve button was replaced under the pointer faster than a click could finish (mousedown on one node, mouseup on its replacement), so clicks were dropped.

## Fix

```
before: tick -> new objects -> <For> remounts row -> refetchOnMount -> tick -> ...
after:  tick -> same request ids -> <For> keeps row  (no new observer, no fetch)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/runtime-sharing/browser-test/fixture.tsx`
- `apps/web/src/features/runtime-sharing/browser-test/share.browser.e2e.ts`
- `apps/web/src/features/runtime-sharing/browser-test/vite.config.ts`
- `apps/web/src/features/settings/components/pending-requests-section.test.tsx`

## Prior art

_not recorded_
