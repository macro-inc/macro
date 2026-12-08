---
pr: 4496
title: "fix(notifications): open GitHub PR notifications in-app on mobile"
date: 2026-07-06
area: "notifications"
crates: []
paths:
  - "js/app/packages/notifications/notification-navigation.ts"
severity: user-facing
source: enriched
---

# fix(notifications): open GitHub PR notifications in-app on mobile

[#4496](https://github.com/macro-inc/macro/pull/4496), merged 2026-07-06.

## Symptom

Tapping a GitHub pull request notification in the mobile Inbox could leave the user on
the Inbox.

## Root cause

The GitHub branch of `getSupportedHandler` used the external URL path, which opened a
separate tab instead of invoking the in-app pull request split.

## Fix

With the pull request summary flag enabled,
`js/app/packages/notifications/notification-navigation.ts` now calls
`openSplitIfNotOpen` with the pull request entity ID. It preserves external navigation
when the flag is disabled.

## How it was found

A user reported that tapping a pull request in the mobile Inbox did nothing.

## Prevention

No new regression test added.

## Prior art

None found.
