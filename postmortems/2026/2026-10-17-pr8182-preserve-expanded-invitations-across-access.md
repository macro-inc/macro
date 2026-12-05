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
source: enriched
---

# fix(email): preserve expanded invitations across access refreshes

[#8182](https://github.com/macro-inc/macro/pull/8182), merged 2026-10-17.

## Symptom

“View original email” on a calendar invitation could repeatedly collapse right after being expanded.

## Root cause

The lightweight email loader supplied no access level, so `BlockLoader.tsx` treated its fallback view access as conflicting with the server's owner confirmation and remounted the block.

## Fix

Apply the first access confirmation in place after a successful permissionless load, including a confirmation that arrives during loading. Preserve reload behavior for actual access changes through `access-updates.ts` and `BlockLoader.tsx`.

## How it was found

Debugging the reported invitation showed the refresh retry counter reaching 199.

## Prevention

Add permission timing and disclosure continuity coverage in `BlockLoader.test.tsx` and `access-updates.test.tsx`.

## Prior art

None found.
