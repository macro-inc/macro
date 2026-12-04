---
pr: 6899
title: "fix(web): turn new app views on without waiting for PostHog"
date: 2026-09-24
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "apps/web/src/lib/core/tests/featureFlags.test.ts"
severity: user-facing
source: backfilled
---

# fix(web): turn new app views on without waiting for PostHog

[#6899](https://github.com/macro-inc/macro/pull/6899), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

Production still flashes on load after #6897. `enable-new-app-views` is at 100% in PostHog, but prod waits for PostHog's answer, which lands after first paint. When it arrives, the sidebar and the Inbox, Tasks, Channels, Drive, and Mail views swap mid-load. Local development and dev.macro.com never waited (`default: DEV_MODE_ENV || undefined`), which is why only prod flashed.

## Fix

`enableNewAppViews` now defaults to `true` everywhere, so the first render is the final one in prod too. It stays a PostHog-keyed flag, so no readers change. `VITE_ENABLE_NEW_APP_VIEWS=false` still disables it locally.

This is the fast fix. Root-cause work continues separately. During every local load, including dev mode, the whole app root is briefly cleared and re-inserted (`cleanChildren` sets `#root.textContent = ""` three times). That is being traced next.

## How it was found

_not recorded_

## Prevention

- `featureFlags.test.ts` asserts that production resolves the flag to `true` without calling PostHog, and that the env override can still turn it off.
- Vitest on `src/lib/core/tests/featureFlags.test.ts`, `src/lib/analytics`, and `src/components/app/split-layout` passes (165 tests).
- `just check` passes.


<div><a href="https://cursor.com/agents/bc-82d2aad7-ebc3-49bc-8d9e-e113628e46bb?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-82d2aad7-ebc3-49bc-8d9e-e113628e46bb&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
