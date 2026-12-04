---
pr: 1373
title: "fix[mobile]: invalidate notifications query"
date: 2026-02-06
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/tauri/src/PushNotification.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: invalidate notifications query

[#1373](https://github.com/macro-inc/macro/pull/1373), merged 2026-02-06.

## Symptom

The mobile notification list could remain stale after the app reopened or a push notification was tapped.

## Root cause

The native visibility and push-notification handlers did not invalidate the cached notification query.

## Fix

On native mobile, `Root.tsx` invalidates user notifications when the document becomes visible. `tauri/src/PushNotification.tsx` also invalidates the query when handling a notification tap.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
