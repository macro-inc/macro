---
pr: 9456
title: "fix(desktop): set up local agents in place and run them with the shell environment"
date: 2026-11-03
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/local-runtime/views/local-runtime-setup-panel.test.tsx"
  - "apps/web/src/features/local-runtime/views/local-runtime-setup-panel.tsx"
  - "apps/web/src/features/settings/components/local-runtime-prompt.test.tsx"
  - "apps/web/src/features/settings/components/local-runtime-prompt.tsx"
  - "apps/web/tauri/src-tauri/src/desktop/macrod.rs"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(desktop): set up local agents in place and run them with the shell environment

[#9456](https://github.com/macro-inc/macro/pull/9456), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

Setting up local agents from the Home invitation sent people to Settings › Runtimes instead of setting up where they were. Once set up, Claude Code failed with "OAuth session expired and could not be refreshed". The desktop app copied only `PATH` from a non-interactive login shell into macrod. Agents therefore missed the credentials and config a terminal has (variables exported from `.zshrc` and similar files), and fell back to stale stored credentials.

## Fix

- The invitation's **Set up** opens the existing setup dialog in place and starts setup right away. The dialog stays open if the runtime starts while setup is running.
- macrod runs with the user's interactive login-shell environment. It is read once, with a timeout and output markers so shell startup text is ignored. `PATH` is merged as before.
- Updated the settings walkthrough.

MACRO-01a1a2bc-e31f-7ea1-9b53-49ec59fc2205

Macro agent session: https://macro.com/app/agent/87d3759e-ac19-5360-94cb-a67c2ee916cb

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/local-runtime/views/local-runtime-setup-panel.test.tsx`
- `apps/web/src/features/settings/components/local-runtime-prompt.test.tsx`

## Prior art

_not recorded_
