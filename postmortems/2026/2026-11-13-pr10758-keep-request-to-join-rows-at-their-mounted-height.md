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
source: backfilled
---

# fix(channels): keep request-to-join rows at their mounted height

[#10758](https://github.com/macro-inc/macro/pull/10758), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

The channel list measures a row once, when it mounts, and only makes up for later growth in rows that are entirely above the viewport (`features/channel/docs/sticky-scrolling.md`). The request-to-join row grew after mount in three ways:

- The answer line was missing while the request loaded.
- The answer line changed height between the 28px buttons and 16px status text. `canAnswer` also flips once participants load.
- The requester's name, fetched after mount, rewrapped the sentence from "email asked to join" to "Name (email) asked to join".

With the old component, a backend-free browser test measured 36→58px on desktop and 72→112px on phone.

Task: https://macro.com/app/task/01a1d5bd-768d-7b25-b7dc-33e3c2ad73fb

## Fix

Text may wrap like message text, as long as it uses only what is known at mount. Anything fetched later either sits on a fixed-height line or arrives with the event.

```
request made ──► channels::request_access looks up the requester's profile name
             ──► ChannelEvent::AccessRequested { requester_name }
             ──► macro.channels channel.access_requested { requester_name? }
             ──► activity payload access_requested { request_id, requester_name? }
             ──► web row: current name (once loaded) ▸ stored name ▸ email
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/browser-test/access-request.browser.e2e.ts`
- `apps/web/src/features/channel/browser-test/access-request.html`
- `apps/web/src/features/channel/browser-test/access-request.tsx`
- `apps/web/src/features/channel/browser-test/playwright.config.ts`
- `apps/web/src/features/channel/browser-test/vite.config.ts`
- `apps/web/src/features/channel/core/system-activity.test.ts`

## Prior art

_not recorded_
