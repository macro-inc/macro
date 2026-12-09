---
pr: 6219
title: "fix(channel_bots): calendar UX in channel mentions"
date: 2026-09-05
area: "channel_bots"
crates:
  - "calendar_events"
  - "channel_bots"
  - "document_storage_service"
  - "email_service"
  - "prompt"
  - "web"
paths:
  - ".sqlx/query-acd7979ca95295b44da587f433e2c20d0308d95e81db97ca65e37891824aee8c.json"
  - "Cargo.lock"
  - "apps/web/src/lib/queries/calendar/keys.ts"
  - "apps/web/src/lib/queries/calendar/mention-preview.ts"
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/lib/queries/calendar/sync.ts"
  - "apps/web/src/lib/queries/calendar/tests/mutations.test.tsx"
  - "apps/web/src/lib/queries/calendar/tests/sync.test.ts"
  - "apps/web/src/lib/queries/preview/preview.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/inbound/toolset/list_calendars.rs"
  - "crates/calendar_events/src/inbound/toolset/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/channel_bots/Cargo.toml"
  - "crates/channel_bots/src/domain/ports.rs"
  - "crates/channel_bots/src/domain/service.rs"
  - "crates/channel_bots/src/domain/service/tests.rs"
  - "crates/channel_bots/src/inbound/bot_trigger_router.rs"
  - "crates/channel_bots/src/outbound/mod.rs"
  - "crates/channel_bots/src/outbound/primary_calendar_time_zones.rs"
  - "crates/prompt/src/channel_mention.rs"
  - "crates/prompt/src/mentions.rs"
  - "docs/AGENT_GUIDE/channels.md"
  - "services/document_storage_service/src/main.rs"
  - "services/email_service/src/api/context.rs"
  - "services/email_service/src/calendar_refresh.rs"
  - "services/email_service/src/lib.rs"
  - "services/email_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(channel_bots): calendar UX in channel mentions

[#6219](https://github.com/macro-inc/macro/pull/6219), merged 2026-09-05.

## Symptom

Channel assistants asked for time zones, calendar IDs rendered as Deleted mention chips, and renaming an event could leave a stale chip.

## Root cause

The channel mention prompt lacked the user's calendar time zone and allowed calendar IDs in mention tags. Event mutations did not consistently invalidate mention previews.

## Fix

`channel_bots/src/domain/service.rs` supplies time in the primary calendar's zone, and `prompt/src/mentions.rs` disallows calendar IDs in mention tags. Calendar mutations send a gateway update, and the frontend invalidates mention previews on that update and local writes.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/calendar/tests/mutations.test.tsx` and `sync.test.ts` cover preview invalidation. `crates/channel_bots/src/domain/service/tests.rs` adds coverage for the calendar time prompt.

## Prior art

None found.
