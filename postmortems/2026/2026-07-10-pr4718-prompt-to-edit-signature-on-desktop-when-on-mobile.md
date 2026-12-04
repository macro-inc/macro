---
pr: 4718
title: "fix(email): prompt to edit signature on desktop when on mobile"
date: 2026-07-10
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/settings/SignatureSection.tsx"
  - "js/app/packages/block-email/component/compose/SignaturePreview.tsx"
severity: user-facing
source: enriched
---

# fix(email): prompt to edit signature on desktop when on mobile

[#4718](https://github.com/macro-inc/macro/pull/4718), merged 2026-07-10.

## Symptom

Mobile signature settings exposed an editor that did not support mobile, and the compose signature information icon depended on hover.

## Root cause

In `settings/SignatureSection.tsx`, the signature editor and Save action were rendered on mobile. `SignaturePreview.tsx` displayed the tooltip trigger on touch devices.

## Fix

Show a desktop-editing message on mobile and retain the reply and forward toggle and Remove action. Hide Save and the compose tooltip trigger on mobile.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
