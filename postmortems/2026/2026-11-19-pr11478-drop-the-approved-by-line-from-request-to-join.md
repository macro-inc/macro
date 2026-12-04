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
source: enriched
---

# fix(channels): drop the approved-by line from request-to-join rows

[#11478](https://github.com/macro-inc/macro/pull/11478), merged 2026-11-19.

## Symptom

A channel showed both the member-added event and an Approved by line for the same join approval.

## Root cause

The client rendered an approver answer alongside the separate membership event.

## Fix

Map approval to `{ kind: 'approved' }` in `SystemActivity.tsx` and omit its answer in `AccessRequestActivityRow.tsx`. Keep the reserved height for stable virtualized layout.

## How it was found

_not recorded_

## Prevention

Cover the approved row in `apps/web/src/features/channel/browser-test/access-request.browser.e2e.ts`.

## Prior art

- [#10758](https://github.com/macro-inc/macro/pull/10758): kept mounted request rows at a stable height.
