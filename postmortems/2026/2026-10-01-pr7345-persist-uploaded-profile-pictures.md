---
pr: 7345
title: "fix(agents): persist uploaded profile pictures"
date: 2026-10-01
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Agents.test.tsx"
  - "apps/web/src/features/settings/Agents.tsx"
  - "apps/web/src/lib/core/constant/servers.test.ts"
  - "apps/web/src/lib/core/constant/servers.ts"
  - "apps/web/src/lib/queries/agents/agents.test.tsx"
  - "apps/web/src/lib/queries/agents/agents.ts"
  - "apps/web/src/lib/queries/agents/avatar.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(agents): persist uploaded profile pictures

[#7345](https://github.com/macro-inc/macro/pull/7345), merged 2026-10-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Agent pictures were embedded as full data URLs in the JSON save request, so larger images could fail to persist. Save was also available while the file was still being read. Upload pictures through the shared upload pipeline (including HEIC conversion) to the static-file service, save only the resulting URL, and disable saving until upload completes. Failed uploads retain the previous picture and allow retrying.

Refresh channel bot caches after agent edits, including global agents with no selected channel IDs, so mention suggestions pick up the new picture. Preserve data/blob URLs when rendering older embedded avatars.

Validation:
- 69 focused tests passed, including upload failures, size limits, reopening team agents, and global-agent cache invalidation.
- `just check` passed (existing editor complexity warning).
- Browser against the local backend: uploaded a 3.6 MB image to a team agent, saved and reloaded, replaced the image and reloaded again, simulated an upload failure, and verified the saved image loads in the channel @-mention picker.
- Full frontend TypeScript check passed (`NODE_OPTIONS=--max-old-space-size=16384 bun run --cwd apps/web type-check`).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/Agents.test.tsx`
- `apps/web/src/lib/core/constant/servers.test.ts`
- `apps/web/src/lib/queries/agents/agents.test.tsx`

## Prior art

_not recorded_
