---
pr: 7283
title: "fix(email): list only personal tags in the email view sidebar"
date: 2026-10-06
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailSidebar.tsx"
  - "apps/web/src/features/property/tags/SidebarTagsSection.test.tsx"
  - "apps/web/src/features/property/tags/SidebarTagsSection.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(email): list only personal tags in the email view sidebar

[#7283](https://github.com/macro-inc/macro/pull/7283), merged 2026-10-06.

## Symptom

The Email sidebar listed team-shared tags alongside personal tags.

## Root cause

`SidebarTagsSection` rendered the full tag tree and had no scope option for the Email caller.

## Fix

Add a `scopes` prop that filters the tree and controls the create dialog's defaults and sharing option. Pass the user scope from `EmailSidebar.tsx`.

## How it was found

_not recorded_

## Prevention

Added personal-only and default-scope cases in `property/tags/SidebarTagsSection.test.tsx`.

## Prior art

None found.
