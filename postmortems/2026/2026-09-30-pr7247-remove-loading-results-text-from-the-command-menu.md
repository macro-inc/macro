---
pr: 7247
title: "fix(command): remove \"Loading results\" text from the command menu"
date: 2026-09-30
area: "command"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: backfilled
---

# fix(command): remove "Loading results" text from the command menu

[#7247](https://github.com/macro-inc/macro/pull/7247), merged 2026-09-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Removes the "Loading results…" text from the Cmd/Ctrl+K command menu.

- Dropped the loading banner that rendered above the results list while entity sources were still loading.
- Dropped the "Loading results…" empty state. While entities are still loading and nothing matches, the empty area stays blank rather than claiming "No results found"; a settled empty category still shows **No results found**.
- Updated `docs/AGENT_GUIDE/navigation.md` to describe the new behavior.

`isLoadingEntities` in `useCommandItems` is kept since it still gates the empty-state copy and is covered by tests.

## How it was found

_not recorded_

## Prevention

- `bunx biome check`, `just check`, and `tsc --noEmit` (with a larger heap; the default `bun run check` OOMs on the Cloud VM) pass.
- `bun run test -- src/features/command`: 9 files, 33 tests pass.
- Verified in the browser against the local Cloud stack: opened the menu repeatedly, typed a non-matching query, and cycled category tabs; no "Loading results…" text appears and the empty state shows "No results found".

[Command menu open with results, no loading banner](https://cursor.com/agents/bc-89c1a37a-dc53-42a7-b50f-e0f344dde034/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcmdk-open-initial.png)
[Command menu empty state showing No results found](https://cursor.com/agents/bc-89c1a37a-dc53-42a7-b50f-e0f344dde034/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcmdk-no-results.png)

Note: `.cursor/frontend.sh` currently fails on Cloud with `justfile does not contain recipe ensure-cache-wasm` because it runs `just ensure-cache-wasm` from the repo root while that recipe lives in `apps/web/justfile`. This PR does not touch it; I worked around it locally to verify.

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-89c1a37a-dc53-42a7-b50f-e0f344dde034?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-89c1a37a-dc53-42a7-b50f-e0f344dde034&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
