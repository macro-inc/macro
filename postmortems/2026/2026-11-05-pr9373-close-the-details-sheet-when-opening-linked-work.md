---
pr: 9373
title: "fix(pr): close the details sheet when opening linked work on touch"
date: 2026-11-05
area: "pr"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pr/component/sidepanel/PrAgentSessionsSection.tsx"
  - "apps/web/src/features/block-pr/component/sidepanel/PrLinkedWorkSection.test.tsx"
  - "apps/web/src/features/block-pr/component/sidepanel/PrLinkedWorkSection.tsx"
  - "apps/web/src/features/block-pr/component/sidepanel/open-from-side-panel.ts"
severity: user-facing
source: backfilled
---

# fix(pr): close the details sheet when opening linked work on touch

[#9373](https://github.com/macro-inc/macro/pull/9373), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

On phones, the pull request details sheet stayed on top of the agent session, channel, or task opened from it. Its Started from link was a bordered pill reading only the tool name, next to a caption repeating it.

## Fix

- Linked work and Agent sessions rows close the sheet on touch before opening the item (`useOpenFromSidePanel`). Desktop is unchanged.
- Started from is a row like Tickets and Channels: the tool icon and the agent session's name, or the external session link.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-pr/component/sidepanel/PrLinkedWorkSection.test.tsx`

## Prior art

_not recorded_
