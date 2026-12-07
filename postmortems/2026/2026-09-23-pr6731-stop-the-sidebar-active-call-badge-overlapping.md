---
pr: 6731
title: "fix(web): stop the sidebar active-call badge overlapping the Chat glyph"
date: 2026-09-23
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/sidebar-next/list-nav.tsx"
severity: user-facing
source: enriched
---

# fix(web): stop the sidebar active-call badge overlapping the Chat glyph

[#6731](https://github.com/macro-inc/macro/pull/6731), merged 2026-09-23.

## Symptom

The active-call badge overlapped the Chat icon in the collapsed sidebar.

## Root cause

The badge was flush with the button's corner, where its size overlapped the inset chat glyph.

## Fix

In `sidebar-next/list-nav.tsx`, reduce the badge size and move it slightly outside the button with negative offsets. The sidebar rail padding accommodates the overhang.

## How it was found

The PR body records a local before-and-after check with active-call state forced on.

## Prevention

No new regression test added.

## Prior art

None found.
