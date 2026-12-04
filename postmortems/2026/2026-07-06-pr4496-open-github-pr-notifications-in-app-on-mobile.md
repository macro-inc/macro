---
pr: 4496
title: "fix(notifications): open GitHub PR notifications in-app on mobile"
date: 2026-07-06
area: "notifications"
crates: []
paths:
  - "js/app/packages/notifications/notification-navigation.ts"
severity: user-facing
source: backfilled
---

# fix(notifications): open GitHub PR notifications in-app on mobile

[#4496](https://github.com/macro-inc/macro/pull/4496), merged 2026-07-06.

## Symptom

_not recorded_

## Root cause

Mobile Inbox rows render through the notification stack and click through to `getSupportedHandler` in `notification-navigation.ts`. Every other notification type opens in-app via `openSplitIfNotOpen`, but the GitHub PR branch still called `openExternalUrl` (`window.open(url, '_blank')`) — left over from before in-app PR viewing existed (note the `TODO(dev-rb/github): Route GitHub PR notifications to /pr.` it carried). Mobile browsers/PWAs frequently no-op a `window.open('_blank')` silently due to stricter user-activation/tab rules, which produces exactly this symptom. Desktop's primary GitHub PR click path (`openEntityInSplitFromUnifiedList` in `next-soup/utils.ts`) already opens PRs in-app via the `pr` split type when `USE_MACRO_PR_SUMMARY_BLOCK` is enabled (on by default) — this path just never matched it.

## Fix

On mobile, tapping a GitHub PR row in the Inbox did nothing — the PR never opened.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
