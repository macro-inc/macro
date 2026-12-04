---
pr: 10758
title: "fix(channels): keep request-to-join rows at their mounted height"
date: 2026-11-13
area: "channels"
crates:
  - "activity"
  - "channels"
  - "sdk"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/SystemActivity.tsx"
  - "apps/web/src/features/channel/browser-test/access-request.browser.e2e.ts"
  - "apps/web/src/features/channel/browser-test/access-request.html"
  - "apps/web/src/features/channel/browser-test/access-request.tsx"
  - "apps/web/src/features/channel/browser-test/playwright.config.ts"
  - "apps/web/src/features/channel/browser-test/vite.config.ts"
  - "apps/web/src/features/channel/components/AccessRequestActivityRow.tsx"
  - "apps/web/src/features/channel/core/system-activity.test.ts"
  - "apps/web/src/features/channel/core/system-activity.ts"
  - "apps/web/src/features/channel/docs/sticky-scrolling.md"
  - "apps/web/src/features/channel/queries/system-activity.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/channelAccessRequestedMetadata.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/channelAccessRequestedMetadataRequesterName.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/activity/src/domain/models.rs"
  - "crates/activity/src/domain/models/test.rs"
  - "crates/channels/AGENTS.md"
  - "crates/channels/fixtures/channel_access_requests.sql"
  - "crates/channels/src/domain/activity.rs"
  - "crates/channels/src/domain/activity/test.rs"
  - "crates/channels/src/domain/broker_events.rs"
  - "crates/channels/src/domain/events.rs"
  - "crates/channels/src/domain/service/access_requests.rs"
  - "crates/channels/src/domain/side_effects.rs"
  - "crates/channels/src/domain/side_effects/test.rs"
  - "crates/channels/src/outbound/pg_channels_repo/access_requests/test.rs"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: enriched
---

# fix(channels): keep request-to-join rows at their mounted height

[#10758](https://github.com/macro-inc/macro/pull/10758), merged 2026-11-13.

## Symptom

A channel request-to-join row changed height after mounting, which could move surrounding content.

## Root cause

Its action line appeared after fetch and changed height between buttons and status text. A late requester name could also rewrap the sentence.

## Fix

Reserve the action-line height in `AccessRequestActivityRow.tsx` for loading and resolved states. Store the requester name in the activity and use it as the initial label.

## How it was found

`access-request.browser.e2e.ts` measured row growth on desktop and phone with the old component.

## Prevention

`channel/browser-test/access-request.browser.e2e.ts` checks stable height, and `channel/core/system-activity.test.ts` covers requester name handling.

## Prior art

None found.
