---
pr: 3528
title: "fix(sidebar): feature flag promo card"
date: 2026-05-26
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): feature flag promo card

[#3528](https://github.com/macro-inc/macro/pull/3528), merged 2026-05-26.

## Symptom

The sidebar could show the premium upgrade card with new pricing disabled.

## Root cause

`AppSidebar` used dismissal and sidebar state without checking the new pricing flag.

## Fix

`sidebar.tsx` resolves the new pricing flag with its override and gates the promotion on it. It keeps the persisted dismissal in the sidebar component.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
