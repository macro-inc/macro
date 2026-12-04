---
pr: 6752
title: "fix(web): call calendar endpoints through the gateway's /calendar route"
date: 2026-09-21
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/constant/servers.ts"
  - "apps/web/src/lib/service-clients/service-email/client.ts"
severity: user-facing
source: enriched
---

# fix(web): call calendar endpoints through the gateway's /calendar route

[#6752](https://github.com/macro-inc/macro/pull/6752), merged 2026-09-21.

## Symptom

The web calendar requests would return 404 after the old email-service calendar routes were removed.

## Root cause

The calendar client built URLs under the email service host, so remote requests used `/email/calendar/` instead of the gateway's calendar namespace.

## Fix

`servers.ts` defines a calendar host, and `service-email/client.ts` uses it for listing calendars and calendar event CRUD and RSVP. The local mapping continues to point at the service that serves the calendar routes locally.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
