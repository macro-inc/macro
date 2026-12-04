---
pr: 7020
title: "fix(web): match Changes toggle height to the PR chip"
date: 2026-09-25
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-changes/components/ChangesToggleButton.tsx"
severity: user-facing
source: backfilled
---

# fix(web): match Changes toggle height to the PR chip

[#7020](https://github.com/macro-inc/macro/pull/7020), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The agent-session header's **Changes +N -M** toggle used the `sm` Button frame (`h-6`, 24px) while the `#NNNN Open` pull request chip beside it (`AgentPullRequestChip`) is `h-7` (28px). On hover the toggle's background was visibly 4px shorter than its neighbour.

This pins the toggle to `h-7`. `cn` runs `tailwind-merge`, so the class overrides the size variant's height without changing the shared `Button` sizes used elsewhere.

## How it was found

_not recorded_

## Prevention

- `bun run test src/features/agent-changes`: 14 files, 72 tests passed.
- `just check` (biome / oxlint / ast-grep): OK.
- Browser verification in the Cursor Cloud stack via the `agent-changes-ui` debug gallery with a PR chip placed beside the toggle (gallery edit was local-only, not committed). Measured with `getBoundingClientRect()`:
  - before: `{"changes":24,"chip":28,"hasH7":false,"hasH6":true}`
  - after: `{"changes":28,"chip":28,"hasH7":true,"hasH6":false}`

[Before/after: Changes toggle vs PR chip height](https://cursor.com/agents/bc-5d222086-9990-4f80-9803-805420837367/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fchanges-toggle-before-after.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-5d222086-9990-4f80-9803-805420837367?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-5d222086-9990-4f80-9803-805420837367&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
