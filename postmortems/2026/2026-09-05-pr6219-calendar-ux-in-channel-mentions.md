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
source: backfilled
---

# fix(channel_bots): calendar UX in channel mentions

[#6219](https://github.com/macro-inc/macro/pull/6219), merged 2026-09-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The channel bot prompt now carries a `<current_time>` block in the user's primary-calendar time zone (EOD = 5 PM local, stated as an assumption), so it stops asking for time zones. The mention prompt now forbids putting calendar ids in mention tags, which rendered as dead "Deleted" chips. Calendar mutations now nudge viewers over the connection gateway and the frontend invalidates mention-chip previews on that signal and on local mutations, so renaming an event updates its chips in place.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/calendar/tests/mutations.test.tsx`
- `apps/web/src/lib/queries/calendar/tests/sync.test.ts`
- `crates/channel_bots/src/domain/service/tests.rs`

## Prior art

_not recorded_
