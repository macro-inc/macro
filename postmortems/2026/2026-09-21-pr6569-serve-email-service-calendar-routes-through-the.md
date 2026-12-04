---
pr: 6569
title: "fix(infra): serve email-service /calendar routes through the gateway"
date: 2026-09-21
area: "infra"
crates: []
paths:
  - "infra/stacks/email-service/service.ts"
severity: internal
source: backfilled
---

# fix(infra): serve email-service /calendar routes through the gateway

[#6569](https://github.com/macro-inc/macro/pull/6569), merged 2026-09-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

After #6202/#6258 moved email-service behind the shared gateway and deleted its own ALB, the Google Calendar `events.watch` webhook — configured at `email-service*.macro.com/calendar/notifications` — lost its public host, so Google's push notifications stopped arriving and calendar sync silently fell back to the 5-minute poll in dev and prod. This adds `/calendar` and `/calendar/*` to email-service's gateway path patterns so the webhook (and the rest of the calendar routes) get a stable public URL at `/calendar` instead of `/email/calendar`; the app already serves those paths at root, so no service change is needed. Once this deploys, `CALENDAR_WATCH_WEBHOOK_URL` is repointed to `https://<gateway-host>/calendar/notifications` (dev + prod) and the watch channels are re-registered so Google delivers to the reachable address.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
