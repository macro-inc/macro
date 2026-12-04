---
pr: 8182
title: "fix(email): preserve expanded invitations across access refreshes"
date: 2026-10-17
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/access-requests/queries/access-updates.test.tsx"
  - "apps/web/src/features/access-requests/queries/access-updates.ts"
  - "apps/web/src/lib/core/internal/BlockLoader.test.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(email): preserve expanded invitations across access refreshes

[#8182](https://github.com/macro-inc/macro/pull/8182), merged 2026-10-17.

## Symptom

_not recorded_

## Root cause

Expanding **View original email** on a calendar invitation could collapse again every second. Email's lightweight loader defaults to `view`, while the access endpoint confirms `owner`; each refresh cleared and remounted the entire email block. Debugging the reported invitation showed the retry counter reaching 199.

## Fix

- Distinguish the first confirmed permission from a later permission change. Adopt the first confirmation in place only after a successful load that supplies no permissions.
- Preserve confirmed access when a lightweight load completes, including confirmations received while loading.
- Keep reloads and sync-source cleanup for actual permission changes, revocation, regrant, and stale permission-bearing loads.
- Preserve document permission loading and failure behavior, including loaders that return an explicitly undefined permission; early access responses cannot enable document share controls before the content loads.
- Add regression coverage for disclosure continuity and permission timing, and document the expected behavior.

[Private browser screenshots: desktop and mobile](http://100.118.55.19:8714/index.html) (Tailscale required). The same disclosure stayed open through repeated real permission responses and window refocus.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/access-requests/queries/access-updates.test.tsx`
- `apps/web/src/lib/core/internal/BlockLoader.test.tsx`

## Prior art

_not recorded_
