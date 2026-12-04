---
pr: 12536
title: "fix(email): show each inbox's own photo in Labels and the label filter"
date: 2026-11-30
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-thread/views/bottom-reply-buttons.tsx"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/browser-test/sidebar-labels.browser.e2e.ts"
  - "apps/web/src/features/email-view/browser-test/sidebar-labels.tsx"
  - "apps/web/src/features/email-view/components/EmailInboxSelector.tsx"
  - "apps/web/src/features/email-view/components/EmailSidebarLabels.tsx"
  - "apps/web/src/features/email-view/components/InboxAvatar.tsx"
  - "apps/web/src/features/email-view/filters/use-label-filter-group.test.tsx"
  - "apps/web/src/features/email-view/filters/use-label-filter-group.tsx"
  - "apps/web/src/features/email-view/views/email-labels-section.test.tsx"
  - "apps/web/src/features/email-view/views/email-labels-section.tsx"
severity: user-facing
source: backfilled
---

# fix(email): show each inbox's own photo in Labels and the label filter

[#12536](https://github.com/macro-inc/macro/pull/12536), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Mail's sidebar Labels section, the Labels group of the Filters menu and the Reply placeholder at the end of an open thread drew each inbox's avatar from its address alone, so an inbox whose address has no Macro profile picture showed initials there while the account picker showed the inbox's own photo. They now pass the inbox's `photo_url` as the picker does; the Labels section, the Filters menu and the picker share one `InboxAvatar` in email-view, whose required `photoUrl` keeps a new caller from dropping it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/browser-test/sidebar-labels.browser.e2e.ts`
- `apps/web/src/features/email-view/browser-test/sidebar-labels.tsx`
- `apps/web/src/features/email-view/filters/use-label-filter-group.test.tsx`
- `apps/web/src/features/email-view/views/email-labels-section.test.tsx`

## Prior art

_not recorded_
