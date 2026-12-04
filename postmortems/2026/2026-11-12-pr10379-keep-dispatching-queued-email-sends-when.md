---
pr: 10379
title: "fix(desktop): keep dispatching queued email sends when navigator.onLine reads offline"
date: 2026-11-12
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/email/email-send-dispatcher.test.ts"
  - "apps/web/src/lib/queries/email/email-send-dispatcher.ts"
  - "docs/architecture/email.md"
severity: user-facing
source: enriched
---

# fix(desktop): keep dispatching queued email sends when navigator.onLine reads offline

[#10379](https://github.com/macro-inc/macro/pull/10379), merged 2026-11-12.

## Symptom

An email send could stay on a native device after the API was reachable again.

## Root cause

 `createEmailSendDispatcher` returned early while `navigator.onLine` was false and
stopped polling. A native webview could stay in that state and never emit an online
event.

## Fix

`apps/web/src/lib/queries/email/email-send-dispatcher.ts` removes the offline gate from
the poll loop. Failed requests use the send journal's bounded retry schedule.

## How it was found

A dispatcher regression reproduced that submit was never attempted with the browser
offline flag held false.

## Prevention

`apps/web/src/lib/queries/email/email-send-dispatcher.test.ts` keeps the flag false
while the API recovers and checks retry without an online event.

## Prior art

None found.
