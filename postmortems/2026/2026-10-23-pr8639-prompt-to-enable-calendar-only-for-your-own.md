---
pr: 8639
title: "fix(calendar): prompt to enable calendar only for your own inboxes"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/CalendarPermissionPrompt.test.tsx"
  - "apps/web/src/features/auth/CalendarPermissionPrompt.tsx"
  - "apps/web/src/features/channel/Call/tests/full-screen-call-prompt.test.tsx"
  - "apps/web/src/lib/core/component/Toast/tests/fake-toast.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): prompt to enable calendar only for your own inboxes

[#8639](https://github.com/macro-inc/macro/pull/8639), merged 2026-10-23.

## Symptom

A viewer could be prompted to enable Calendar for another user's delegated inbox, including over a mobile event drawer.

## Root cause

`CalendarPermissionPrompt` treated all returned email links as owned by the current viewer. The list also contains delegated inboxes.

## Fix

Check the link's owner ID against the current user before prompting. Keep delegated links out of the consent flow.

## How it was found

A user saw the consent prompt for a delegated inbox.

## Prevention

Updated owned and delegated link coverage in `CalendarPermissionPrompt.test.tsx`.

## Prior art

None found.
