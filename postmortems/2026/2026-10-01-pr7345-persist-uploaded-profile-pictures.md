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
source: enriched
---

# fix(agents): persist uploaded profile pictures

[#7345](https://github.com/macro-inc/macro/pull/7345), merged 2026-10-01.

## Symptom

Larger agent profile pictures could fail to persist. Saving could also start while the picture was still being read.

## Root cause

`settings/Agents.tsx` embedded the full image as a data URL in the save payload and did not wait for image preparation.

## Fix

The settings form uses `useUploadAgentAvatarMutation` to upload the image and saves the returned URL. Saving waits for the upload, and agent edits refresh channel bot caches so suggestions pick up the picture.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/Agents.test.tsx` covers upload before save and persistence on reopen. The tests for agent queries and URL helpers cover cache refresh and embedded URL handling.

## Prior art

None found.
