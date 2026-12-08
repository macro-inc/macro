---
pr: 8007
title: "fix(icons): use calendar icon for ICS files"
date: 2026-10-13
area: "icons"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/EntityIcon.tsx"
severity: user-facing
source: enriched
---

# fix(icons): use calendar icon for ICS files

[#8007](https://github.com/macro-inc/macro/pull/8007), merged 2026-10-13.

## Symptom

Calendar invite attachments and documents displayed the unknown-file icon.

## Root cause

The shared icon resolver in `apps/web/src/lib/core/component/EntityIcon.tsx` did not map the `.ics` extension.

## Fix

Both extension and document resolution now return the calendar icon for `ics`. Attachment pills and document icons use the shared mapping.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
