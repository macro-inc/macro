---
pr: 8155
title: "fix(icons): preserve calendar icons for ICS attachments"
date: 2026-10-16
area: "icons"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitLabel.tsx"
  - "apps/web/src/features/drive-view/components/FileDetailBreadcrumbItem.tsx"
  - "apps/web/src/features/email-message/components/attachment-pill.tsx"
  - "apps/web/src/lib/core/component/EntityIcon.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(icons): preserve calendar icons for ICS attachments

[#8155](https://github.com/macro-inc/macro/pull/8155), merged 2026-10-16.

## Symptom

Calendar invite attachments could show a generic icon in email and in desktop or mobile file headers.

## Root cause

Attachment pills matched exact MIME types, and the generic viewer headers discarded the file's stored extension.

## Fix

The attachment pill recognizes `.ics` names and calendar MIME variants. `FileDetailBreadcrumbItem.tsx`, `SplitLabel.tsx`, and the mobile header forward the extension to the shared icon mapping.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8007](https://github.com/macro-inc/macro/pull/8007): Earlier fix for identifying calendar attachments.
