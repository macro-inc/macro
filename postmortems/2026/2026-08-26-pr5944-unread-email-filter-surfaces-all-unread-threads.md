---
pr: 5944
title: "fix(inbox): unread email filter surfaces all unread threads"
date: 2026-08-26
area: "inbox"
crates:
  - "email"
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "crates/email/src/outbound/email_pg_repo/dynamic/filters.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/tests.rs"
  - "crates/email/src/outbound/email_pg_repo/test/dynamic_query.rs"
severity: user-facing
source: backfilled
---

# fix(inbox): unread email filter surfaces all unread threads

[#5944](https://github.com/macro-inc/macro/pull/5944), merged 2026-08-26.

## Symptom

The inbox unread/read filter injected `emailSeen` → `EmailLiteral::NotificationSeen`, but emails were never filtered by read state. Two bugs compounded:

1. `build_thread_email_filter` treated `NotificationSeen` as SQL `TRUE` (noop)
2. Even after wiring it to `t.is_read`, `has_thread_literals` omitted `NotificationSeen`, so the candidate WHERE never received the clause

Symptoms matched the report: unread pages mixed in read emails, and scrolling revealed more unread threads only because pagination walked an unfiltered email set.

## Root cause

_not recorded_

## Fix

- Compile `NotificationSeen` to `t.is_read = TRUE/FALSE`
- Classify `NotificationSeen` / `NotificationDone` as thread literals (not message literals) so the candidate query applies them
- Client-side inbox read/unread enforcement via `unreadFilterFn` as defense in depth
- Enable `channelThreadSeen` in the inbox read filter query

## How it was found

_not recorded_

## Prevention

- `cargo test -p email --features outbound notification_seen` — 5 passed (SQL compile + full-query + sqlx integration against mixed read/unread inbox threads)
- Manual inbox Status Unread/Read filter exercised in local stack (no Gmail connected locally; channel notification read/unread path verified in UI)

[Unread filter active empty inbox](https://cursor.com/agents/bc-01a03b53-ee24-7cdc-959c-1cb04e5abf1e/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Finbox-unread-filter-empty.webp)
[Unread filter selected in status menu](https://cursor.com/agents/bc-01a03b53-ee24-7cdc-959c-1cb04e5abf1e/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Finbox-unread-filter-selected.webp)
[Read filter shows read item](https://cursor.com/agents/bc-01a03b53-ee24-7cdc-959c-1cb04e5abf1e/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Finbox-read-filter-shows-read-email.webp)
[inbox-unread-email-filter-fix-demo.mp4](https://cursor.com/agents/bc-01a03b53-ee24-7cdc-959c-1cb04e5abf1e/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Finbox-unread-email-filter-fix-demo.mp4)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#my-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-01a03b53-ee24-7cdc-959c-1cb04e5abf1e?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-01a03b53-ee24-7cdc-959c-1cb04e5abf1e&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
