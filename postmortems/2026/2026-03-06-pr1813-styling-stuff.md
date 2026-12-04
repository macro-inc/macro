---
pr: 1813
title: "fix(email): Styling stuff"
date: 2026-03-06
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/CollapsedMessage.tsx"
  - "js/app/packages/block-email/component/EmailMessageTopBar.tsx"
  - "js/app/packages/core/component/Message.tsx"
severity: user-facing
source: enriched
---

# fix(email): Styling stuff

[#1813](https://github.com/macro-inc/macro/pull/1813), merged 2026-03-06.

## Symptom

On mobile, collapsed email names were too close to avatars and expanded headers were vertically misaligned. Expanding a message also shifted its top spacing.

## Root cause

`CollapsedMessage.tsx` used a padding calculation that became negative on mobile. `EmailMessageTopBar.tsx` lacked alignment to avatar height, and the two message states used different top padding.

## Fix

Use `--body-padding` for collapsed message text and align the expanded top bar to `--user-icon-width`. Apply `pt-2` to both `CollapsedMessage.tsx` and the shared `Message.tsx` at the affected positions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
