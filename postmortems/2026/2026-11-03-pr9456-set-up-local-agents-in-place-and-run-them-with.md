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
source: enriched
---

# fix(desktop): set up local agents in place and run them with the shell environment

[#9456](https://github.com/macro-inc/macro/pull/9456), merged 2026-11-03.

## Symptom

Home setup redirected users to Settings, and a locally installed agent could report an expired OAuth session despite working in a terminal.

## Root cause

The prompt navigated away instead of opening setup locally. The desktop runtime copied only the path from a non-interactive login shell, missing credentials exported by interactive shell setup.

## Fix

The Home prompt opens the existing setup dialog and starts setup in place. The desktop `macrod.rs` launcher uses the shell environment for runtime startup.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/components/local-runtime-prompt.test.tsx` and the local setup panel test cover the in-place flow.

## Prior art

None found.
