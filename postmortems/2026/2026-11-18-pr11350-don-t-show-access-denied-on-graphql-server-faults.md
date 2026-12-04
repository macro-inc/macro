---
pr: 11350
title: "fix(channels): don't show access denied on GraphQL server faults"
date: 2026-11-18
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Channel/create-channel-unread-navigation.ts"
  - "apps/web/src/features/channels-view/channels-view.test.tsx"
  - "apps/web/src/features/channels-view/primitives/create-channel-detail.test.ts"
  - "apps/web/src/features/channels-view/primitives/create-channel-detail.ts"
  - "apps/web/src/lib/core/util/request-error.test.ts"
  - "apps/web/src/lib/core/util/request-error.ts"
  - "apps/web/src/lib/queries/channel/browser-test/access.browser.e2e.ts"
  - "apps/web/src/lib/queries/channel/browser-test/harness.tsx"
  - "apps/web/src/lib/queries/channel/detail-cache.test.ts"
  - "apps/web/src/lib/queries/channel/notification-refresh.test.ts"
  - "apps/web/src/lib/queries/channel/notification-refresh.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): don't show access denied on GraphQL server faults

[#11350](https://github.com/macro-inc/macro/pull/11350), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Macro task: https://macro.com/app/task/01a1ef9e-ed02-760c-b792-b8be99714bd7

During a storage outage, Soup answered `ChannelDetailSoup` with HTTP 200 and uncoded GraphQL errors on `user.soup`. The channel detail counted every non-transient error as a refusal, so a member's open channel switched to "You don't have access to this channel". It stayed that way until the channel was reopened, for three reasons:
- the denied state survives revalidation;
- the channel's notification refresh blocked itself after one such error;
- the denied page never retries.

On the day of the outage, client logs showed these refresh failures in about 60 web sessions. The backend failure is tracked separately.

## Fix

```
error from the detail query
  ├─ refusal (HTTP 401/403, UNAUTHORIZED/FORBIDDEN/NOT_FOUND/GONE) → access denied
  └─ anything else → keep the open/cached channel, else "Conversation unavailable" + Retry

notification refresh error
  ├─ transport failure or GraphQL server fault (uncoded / INTERNAL*) → back off 1s…30s, retry
  └─ anything else → blocked until an explicit refresh (unchanged)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/channels-view.test.tsx`
- `apps/web/src/features/channels-view/primitives/create-channel-detail.test.ts`
- `apps/web/src/lib/core/util/request-error.test.ts`
- `apps/web/src/lib/queries/channel/browser-test/access.browser.e2e.ts`
- `apps/web/src/lib/queries/channel/browser-test/harness.tsx`
- `apps/web/src/lib/queries/channel/detail-cache.test.ts`
- `apps/web/src/lib/queries/channel/notification-refresh.test.ts`

## Prior art

_not recorded_
