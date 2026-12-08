---
pr: 3595
title: "fix(share): dropdown scoping and share modal styles"
date: 2026-05-27
area: "share"
crates: []
paths:
  - "js/app/packages/core/component/ForwardToChannel.tsx"
  - "js/app/packages/core/component/TopBar/ShareButton.tsx"
  - "js/app/packages/ui/components/Dialog.tsx"
  - "js/app/packages/ui/components/Dropdown.tsx"
severity: user-facing
source: enriched
---

# fix(share): dropdown scoping and share modal styles

[#3595](https://github.com/macro-inc/macro/pull/3595), merged 2026-05-27.

## Symptom

_not recorded_

## Root cause

The shared dropdown did not expose a way to resolve its mount against a nearby portal
scope, and the share modal lacked an isolated stacking context.

## Fix

`js/app/packages/ui/components/Dropdown.tsx` adds local portal mount resolution through
a nearby `portal-scope` element. The shared dialog and `ShareButton.tsx` add isolation
to their scoped containers, and the share and forwarding panels adjust spacing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
