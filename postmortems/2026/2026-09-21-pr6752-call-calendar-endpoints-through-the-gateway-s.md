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
source: backfilled
---

# fix(web): call calendar endpoints through the gateway's /calendar route

[#6752](https://github.com/macro-inc/macro/pull/6752), merged 2026-09-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The web calendar client built its URLs from `${emailHost}/calendar/*`, which resolves to `/email/calendar/*` — a path only email-service serves and that 404s once email-service stops mounting its calendar routes at cutover. This repoints the five calendar CRUD calls (`listCalendars`, create/update/delete event, rsvp) at a new `calendar-service` host (`${gatewayHost}/calendar`), dropping the redundant `/calendar` path segment they carried. The gateway already routes `/calendar/*` — to email-service today, flipping to calendar-service at cutover — and both services serve the identical shapes there, so these calls are correct both before and after the flip with no deploy sequencing. Disconnecting calendar for an inbox (`/email/links/{id}/calendar`) stays on email-service, where that route lives permanently.

Locally there is no gateway, so `calendar-service` points straight at email-service's `:8087` (which still serves `/calendar/*`); it switches to calendar_service's own port once that service joins the local stack. The generated Orval client's calendar methods are unused by the app (only its sibling schema types are imported; the sole importer of `generated/client` is `orval.config.ts` itself), so no generated code was regenerated or hand-edited here.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
