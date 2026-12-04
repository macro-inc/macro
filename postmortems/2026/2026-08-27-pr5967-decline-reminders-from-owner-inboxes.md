---
pr: 5967
title: "fix(calendar): decline reminders from owner inboxes"
date: 2026-08-27
area: "calendar"
crates:
  - "calendar_events"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-dd4f3ff26fd5c8c3f30f135559175d052a10ea7ef88c811c0dec8508bfc5d09a.json"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/calendarAttendee.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/calendarAttendee.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: backfilled
---

# fix(calendar): decline reminders from owner inboxes

[#5967](https://github.com/macro-inc/macro/pull/5967), merged 2026-08-27.

## Symptom

_not recorded_

## Root cause

On a Workspace-shared calendar, Jacob's entity can store `is_self` on jackson@. Jacob's reminder then follows Jackson's RSVP.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Failing repro first, then the fix.

Before, `cargo test -p calendar_events --features postgres --lib reminder_decline_follows_owner_inbox_not_calendar_self` panicked:

`a coworker's declined self row must not suppress the owner's reminder`

After the join, that test passes. Nearby reminder tests pass. Full `cargo test -p calendar_events --features postgres --lib` is 107 passed. `SQLX_OFFLINE=true RUSTFLAGS='-Dwarnings' cargo clippy -p calendar_events --features 'google,schema,inbound,postgres'` is clean.



<div><a href="https://cursor.com/agents/bc-2891aa86-4fe5-45bb-a92f-6e5a08588b74?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-2891aa86-4fe5-45bb-a92f-6e5a08588b74&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
