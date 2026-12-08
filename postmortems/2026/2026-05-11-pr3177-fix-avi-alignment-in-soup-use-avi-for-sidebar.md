---
pr: 3177
title: "fix(avatar): fix avi alignment in soup, use avi for sidebar channels"
date: 2026-05-11
area: "avatar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/entity/src/extractors/entity-icon.tsx"
severity: user-facing
source: enriched
---

# fix(avatar): fix avi alignment in soup, use avi for sidebar channels

[#3177](https://github.com/macro-inc/macro/pull/3177), merged 2026-05-11.

## Symptom

Direct-message avatars in Soup were misaligned.

## Root cause

The direct-message icon wrapper in `entity-icon.tsx` filled its bounds without using a flex layout.

## Fix

The icon wrapper uses flex layout. The unread-channel sidebar's letter fallback uses the shared `Avatar` primitive.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
