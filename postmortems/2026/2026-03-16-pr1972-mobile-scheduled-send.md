---
pr: 1972
title: "fix(email): Mobile scheduled send"
date: 2026-03-16
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/date-selector.tsx"
  - "js/app/packages/block-email/component/email-date-selector.tsx"
severity: user-facing
source: backfilled
---

# fix(email): Mobile scheduled send

[#1972](https://github.com/macro-inc/macro/pull/1972), merged 2026-03-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **Fix scheduled send date picker positioning on mobile**: In the reply compose (BaseInput), the date picker modal now renders inline (without a portal) on mobile so it shifts up correctly with the compose box when the keyboard opens. The Compose page retains the portal behavior since it needs to escape overflow containers.
- **Fix touch selection on mobile**: Added `onPointerDown` with `preventDefault` on date picker items and the "Clear" button to prevent input blur from closing the combobox before the selection click event fires.
- **Close modal on date selection**: The date picker now closes automatically after selecting a date/time or pressing "Clear", instead of staying open.
- **Compact mode on mobile**: On mobile, the date selector trigger only shows the clock icon (no date text) to save space. The icon is colored with the accent color when a scheduled time is set. On desktop, the full date text with accent background pill is preserved.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
