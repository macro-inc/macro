---
pr: 736
title: "fix(crm): keep the phone CRM settings header below the status bar"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/settings-header.tsx"
  - "apps/web/tests/functional/crm-email-privacy.spec.ts"
  - "apps/web/tests/functional/crm-email-privacy/fixture.tsx"
  - "postmortems/2026/2026-12-10-pr736-keep-the-phone-crm-settings-header-below-the-status-bar.md"
severity: user-facing
source: written
---

# fix(crm): keep the phone CRM settings header below the status bar

[#736](https://github.com/macro-inc/macro-internal/pull/736).

## Symptom

On phones, the CRM settings pane's header (Close settings and the
"Settings" title) was drawn under the status bar for anyone already
contributing their email to CRM. With the email opt-in banner above it, the
header sat correctly below the banner.

## Root cause

The header padded its top by
`var(--mobile-content-inset-top, var(--safe-top))`. The settings pane opens
in the CRM workspace's detail frame, and `CollectionPanes` sets
`--mobile-content-inset-top` on that frame to the height of the top bar
floating in it, or to 0 when none does (#9847). The settings pane has no
floating top bar, so the variable was 0, its `--safe-top` fallback never
applied, and the header got no status-bar inset. The opt-in banner hid the
problem by taking the status-bar inset itself; #627's postmortem assumed the
header already padded by `--safe-top`.

## Fix

The header pads by `--safe-top`, as the floating top bar in the same frame
does (`ViewShell.tsx`). The opt-in banner still sets `--safe-top` to 0 for
the content after it, so under the banner the header adds no second gap.
The header moves into `settings-header.tsx`, with its navigation
controls passed in as a slot, so the functional fixture can render it.

## How it was found

The dev walk of #627 (the opt-in banner fix), which measured the settings
header with and without the banner.

## Prevention

`crm-email-privacy.spec.ts` renders the real header inside the real
`CollectionPanes` detail frame and checks, for 59, 47, 24 and 0 px status
bars, that the header clears the status bar without the banner and sits
right under the banner with it. The no-banner cases fail on the previous
header.

## Prior art

- #627 (`2026-12-10-pr627-keep-the-email-opt-in-banner-below-the-phone-status-bar.md`):
  the sibling banner fix; pad once by `--safe-top`, zero it for what follows.
- #617 (`2026-12-10-pr617-reach-pipeline-views-on-phones-and-name-board-cards-by-record.md`):
  the opposite case; a view under the floating CRM header must pad by the
  content inset.
- #8775 (`2026-10-24-pr8775-keep-the-phone-pr-top-bar-below-the-status-bar.md`):
  same symptom on the phone PR top bar.
- #8395 (`2026-10-20-pr8395-reserve-top-chrome-in-crm-and-detail-views.md`):
  the element that owns the top spacing reserves the inset once.
- #9847 (no postmortem): made the detail frame set the content inset to 0
  when no top bar floats in it.
