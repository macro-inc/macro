---
pr: 9275
title: "fix(email): drop the Experimental badge from the Focus tab"
date: 2026-10-31
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/features/email-view/components/EmailSidebar.tsx"
  - "apps/web/src/features/email-view/constants.ts"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): drop the Experimental badge from the Focus tab

[#9275](https://github.com/macro-inc/macro/pull/9275), merged 2026-10-31.

## Symptom

The mobile Focus email tab was wider than the other tabs because it showed an Experimental badge.

## Root cause

`EMAIL_FOCUS_TAB` carried a badge and the email header, sidebar, and mobile tabs rendered it.

## Fix

`constants.ts` removes the separate badge-bearing tab object. The header, sidebar, and mobile tab strip render the plain Focus label.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
