---
pr: 10583
title: "fix(email): put the mobile reply row on the dock's surface"
date: 2026-11-13
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/views/bottom-reply-buttons.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): put the mobile reply row on the dock's surface

[#10583](https://github.com/macro-inc/macro/pull/10583), merged 2026-11-13.

## Symptom

The floating mobile email action row looked different from the dock, and disabled previous or next buttons became translucent.

## Root cause

The action button's disabled opacity applied to the whole chrome-colored element.

## Fix

Use `MobileDockIsland` in `bottom-reply-buttons.tsx` so the surface uses the dock styling. Dim the disabled action glyph while keeping the island opaque.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
