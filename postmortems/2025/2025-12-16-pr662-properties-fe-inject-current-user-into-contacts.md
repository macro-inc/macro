---
pr: 662
title: "fix [properties-fe] - inject current user into contacts list for entity property selection"
date: 2025-12-16
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/Properties/component/modal/shared/PropertyEntitySelector.tsx"
  - "js/app/packages/websocket/utils/until-event.ts"
severity: user-facing
source: enriched
---

# fix [properties-fe] - inject current user into contacts list for entity property selection

[#662](https://github.com/macro-inc/macro/pull/662), merged 2025-12-16.

## Symptom

Users could not select themselves in an entity property picker if their own user was absent from contacts.

## Root cause

The user-only and mixed option lists in `PropertyEntitySelector` were both built directly from `contacts()`.

## Fix

Use the current user ID and display name to add the current user to the candidate list when missing. Build both option lists from the augmented contacts and retain existing entries when the user is already present.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
