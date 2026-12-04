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
source: backfilled
---

# fix(icons): preserve calendar icons for ICS attachments

[#8155](https://github.com/macro-inc/macro/pull/8155), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

ICS attachments can still show a generic file icon after #8007: email pills only match exact MIME types, while desktop breadcrumbs and mobile file headers discard the stored extension when opening the generic viewer.

## Fix

- Recognize `.ics` filenames, `application/ics`, and parameterized calendar MIME types in email attachment pills.
- Preserve the stored file extension when selecting icons in desktop and mobile file headers, using the shared icon mapping and existing unknown-file fallback.
- Accept extension strings in `EntityIcon` without unsafe casts and document the behavior in the calendar guide.

Browser evidence (tailnet access required): [desktop](http://100.118.55.19:8701/desktop.png), [phone](http://100.118.55.19:8701/phone.png), [tablet](http://100.118.55.19:8701/tablet.png). The generic viewer retains its download and share actions.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
