---
pr: 656
title: "fix(soup): fix layout thrash on help drawer toggle"
date: 2025-12-15
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/Soup.tsx"
severity: user-facing
source: enriched
---

# fix(soup): fix layout thrash on help drawer toggle

[#656](https://github.com/macro-inc/macro/pull/656), merged 2025-12-15.

## Symptom

Toggling the Help Drawer caused the Soup layout to shift.

## Root cause

In `Soup.tsx`, a conditional class changed the view's vertical padding based on the drawer state.

## Fix

Remove the drawer-dependent `pt-2 pb-0` class from `Soup`. The drawer toggle no longer changes that container's padding.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
