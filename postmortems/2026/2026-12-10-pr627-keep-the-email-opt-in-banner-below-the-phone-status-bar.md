---
pr: 627
title: "fix(crm): keep the email opt-in banner below the phone status bar"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/tests/functional/crm-email-privacy.spec.ts"
  - "apps/web/tests/functional/crm-email-privacy/fixture.tsx"
  - "postmortems/2026/2026-12-10-pr627-keep-the-email-opt-in-banner-below-the-phone-status-bar.md"
severity: user-facing
source: written
---

# fix(crm): keep the email opt-in banner below the phone status bar

[#627](https://github.com/macro-inc/macro-internal/pull/627).

## Symptom

On phones, the "Your emails aren't contributing to CRM" banner at the top of
the CRM list and CRM settings panes was drawn under the status bar, so it
could not be read or tapped, while the pane's own controls started below it.

## Root cause

The banner was a plain first row of the pane with no top safe-area padding.
The pane's floating header and settings header pad themselves by
`--safe-top`, so they cleared the status bar and the banner above them did
not.

## Fix

The banner wraps the pane's content, as the app status banner does in
`Layout.tsx`: on touch it pads itself by `--safe-top`, and the content after
it sets `--safe-top` to 0 through a sibling selector, so it does not pad for
the status bar again. The banner's query is read only inside its own
`Suspense`, so a cached query that reads as pending for a microtask cannot
suspend the CRM split, and the banner paints above the detail pane's top-edge
fade.

## How it was found

A user report with a phone screenshot.

## Prevention

`crm-email-privacy.spec.ts` checks the banner's text and button sit below
59, 47, 24 and 0 px status bars, that the list tabs follow it without a second
status-bar gap, that it adds none under the app status banner, and that
Review and opt in opens and closes the review by touch and keyboard. The
status-bar cases fail on the previous banner.

## Prior art

- #8775 (`2026-10-24-pr8775-keep-the-phone-pr-top-bar-below-the-status-bar.md`):
  same symptom on the phone PR top bar; pad by the inset once and reset it
  for the body below.
- #8395 (`2026-10-20-pr8395-reserve-top-chrome-in-crm-and-detail-views.md`):
  CRM panes reserve the top inset once, at the element that owns it.
- #13774 (`2026-12-04-pr13774-keep-images-and-videos-clear-of-the-touch-header-and-bottom-bar.md`):
  pad once, zero the inset for the contents.
- #12181 (`2026-12-02-pr12181-fit-channel-chrome-to-side-safe-areas-and.md`):
  never re-add an inset a parent already supplies.
