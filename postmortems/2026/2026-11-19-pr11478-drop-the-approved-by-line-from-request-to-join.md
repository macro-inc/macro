---
pr: 11478
title: "fix(channels): drop the approved-by line from request-to-join rows"
date: 2026-11-19
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/SystemActivity.tsx"
  - "apps/web/src/features/channel/browser-test/access-request.browser.e2e.ts"
  - "apps/web/src/features/channel/components/AccessRequestActivityRow.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): drop the approved-by line from request-to-join rows

[#11478](https://github.com/macro-inc/macro/pull/11478), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Approving a request to join showed the one event twice in the channel timeline: the usual "[approver] added [requester]" row, and "Approved by [approver]" under the request. The added row already shows who let the requester in.

## Fix

- `AccessRequestActivityRow.tsx`: the approved outcome no longer renders an answer, and it no longer carries the approver's name. The answer line stays at its fixed height, so the row keeps the height it had when it mounted, as the loading and unavailable states already do. Denied and withdrawn rows are unchanged. Collapsing the line would change the row's height after the channel list has measured it.
- `SystemActivity.tsx`: maps an approved request to `{ kind: 'approved' }`.
- The text was rendered on the client from the request's status and was never stored or translated, so no data change is needed and existing approved requests drop the line too. Desktop and phone share this row. No notification, inbox or search text used it.
- The browser suite checks that an approved row shows no answer and no buttons. The height test still covers the approved state.
- `docs/agent-guide/channels.md` describes the new approved row.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/browser-test/access-request.browser.e2e.ts`

## Prior art

_not recorded_
