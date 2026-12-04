---
pr: 6245
title: "fix(agent): use shared channel message width"
date: 2026-09-07
area: "agent"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/Block.tsx"
  - "apps/web/src/features/block-agent/component/Transcript.tsx"
  - "apps/web/src/features/block-agent/debug/replay/Replay.tsx"
severity: user-facing
source: backfilled
---

# fix(agent): use shared channel message width

[#6245](https://github.com/macro-inc/macro/pull/6245), merged 2026-09-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Replace the agent transcript row `w-full md:w-1/2` constraint with `macro-message-width`.
- Apply the same shared utility to the production agent composer.
- Keep the agent replay harness aligned with production by updating its composer wrapper too.

The shared utility remains 100% width below 640px, so the mobile full-width behavior from #6229 is preserved. At larger widths, the transcript and composer now use the same centered, 920px-capped column as channel messages.

## How it was found

_not recorded_

## Prevention

- `bun run check`
- `bunx vitest run "src/features/block-agent"` (86 tests passed)
- `git diff --check`
- Loaded the app through the local Vite server; an end-to-end agent transcript check was unavailable because the accessible session belonged to a different local backend.

## Prior art

_not recorded_
