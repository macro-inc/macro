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
source: backfilled
---

# fix(email): Styling stuff

[#1813](https://github.com/macro-inc/macro/pull/1813), merged 2026-03-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **Fixed collapsed message avatar-to-name spacing on mobile**: Changed the text container's `padding-left` in `CollapsedMessage.tsx` from a calc that produced an invalid negative value on mobile to `var(--body-padding)`, matching the expanded message's spacing pattern.
- **Fixed expanded message top bar vertical alignment on mobile**: Added `min-height: var(--user-icon-width)` with `flex items-center` to `EmailMessageTopBar.tsx` so the sender/recipient text is vertically centered with the profile photo. Includes a small `-mt-1` nudge on mobile only (`sm:mt-0`) to fine-tune alignment.
- **Fixed spacing jump when expanding a message**: Reduced `pt-4` to `pt-2` in the shared `Message.tsx` component and updated `CollapsedMessage.tsx` from `pt-1.5` to `pt-2` so both collapsed and expanded messages use the same top spacing — eliminating the layout shift on expand.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
