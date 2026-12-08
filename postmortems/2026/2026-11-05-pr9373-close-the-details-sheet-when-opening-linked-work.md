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
source: enriched
---

# fix(pr): close the details sheet when opening linked work on touch

[#9373](https://github.com/macro-inc/macro/pull/9373), merged 2026-11-05.

## Symptom

Opening linked work from a pull request on a phone left the details sheet covering the destination.

## Root cause

The linked work and agent session rows opened the target without dismissing the mobile sheet.

## Fix

Route those rows through `useOpenFromSidePanel` so touch navigation closes the sheet first. Render Started from as a regular row with the session name or external link.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/block-pr/component/sidepanel/PrLinkedWorkSection.test.tsx`.

## Prior art

None found.
