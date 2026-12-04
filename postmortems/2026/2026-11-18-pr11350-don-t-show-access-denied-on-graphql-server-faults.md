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
source: enriched
---

# fix(channels): don't show access denied on GraphQL server faults

[#11350](https://github.com/macro-inc/macro/pull/11350), merged 2026-11-18.

## Symptom

A storage outage could replace a member's open channel with an access denied page until it was reopened.

## Root cause

The channel detail handler treated non-transient GraphQL errors as authorization refusals. Its notification refresh stopped after the first fault.

## Fix

Reserve denied state for explicit access errors and retain the current channel or offer a retry on other faults. Retry transient notification refresh faults with backoff.

## How it was found

Outage logs showed uncoded GraphQL failures affecting about 60 web sessions.

## Prevention

Cover classification and recovery in `request-error.test.ts`, `create-channel-detail.test.ts`, `notification-refresh.test.ts`, and `access.browser.e2e.ts`.

## Prior art

None found.
