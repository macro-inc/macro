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
source: enriched
---

# fix(email): show each inbox's own photo in Labels and the label filter

[#12536](https://github.com/macro-inc/macro/pull/12536), merged 2026-11-30.

## Symptom

Mail Labels, its label filter, and the Reply placeholder could show initials for an inbox whose photo was visible in the account picker.

## Root cause

Those surfaces passed only the inbox address and did not pass its provider photo.

## Fix

`InboxAvatar.tsx` requires the inbox photo URL and is shared by the picker and label surfaces. `bottom-reply-buttons.tsx` also supplies the inbox's photo to the Reply placeholder.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-view/browser-test/sidebar-labels.browser.e2e.ts`, `apps/web/src/features/email-view/filters/use-label-filter-group.test.tsx`, and `apps/web/src/features/email-view/views/email-labels-section.test.tsx` update inbox avatar coverage.

## Prior art

None found.
