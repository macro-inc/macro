---
pr: 7849
title: "fix(agents): bundle transcript fold worker explicitly"
date: 2026-10-09
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/scripts/agent-fold-packaging.test.ts"
  - "apps/web/src/lib/core/agent-fold/client.test.ts"
  - "apps/web/src/lib/core/agent-fold/client.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): bundle transcript fold worker explicitly

[#7849](https://github.com/macro-inc/macro/pull/7849), merged 2026-10-09.

## Symptom

Agent session transcripts failed to render in production because their fold worker did not start.

## Root cause

In `lib/core/agent-fold/client.ts`, moving worker URL construction away from the direct Worker constructor hid the entry from Vite's transform. The build emitted raw TypeScript as a data URL.

## Fix

Import the worker with `?worker&url` so Vite produces a worker bundle. Keep worker construction lazy and report its URL on startup failure.

## How it was found

The deployed source map showed the worker URL construction that bypassed the transform.

## Prevention

Add `apps/web/scripts/agent-fold-packaging.test.ts` using the real build configuration, and update startup error tests in `client.test.ts`.

## Prior art

- [#7817](https://github.com/macro-inc/macro/pull/7817): Moved the worker URL outside its constructor, preventing the build transform.
