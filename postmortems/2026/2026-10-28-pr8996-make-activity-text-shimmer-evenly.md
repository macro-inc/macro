---
pr: 8996
title: "fix(agents): make activity text shimmer evenly"
date: 2026-10-28
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-agent/ui/TextShimmer.tsx"
  - "apps/web/src/index.css"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): make activity text shimmer evenly

[#8996](https://github.com/macro-inc/macro/pull/8996), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Agent activity labels could show an extra highlight at one edge, and switching from Working to Thinking restarted the sweep.

MACRO-01a18098-47e2-7f42-9796-5a227fc37b28

## Fix

- Keep both states on the existing `TextShimmer` component and shared `magic-chip-shimmer` class. Preserve the 250% gradient width, theme brightness, 1.8-second period, and linear easing.
- Disable gradient tiling and move the highlight between positions where it lies just outside either edge, covering the full label once per cycle.
- Use the page clock for the animation offset so remounting a status continues the existing phase. Apply the same treatment on phones and retain reduced-motion and settled-text behavior.
- Update the web guide and AI session walkthrough with the shared-shimmer convention and visual checks.

App preview: https://wolf-macro-google:3119/app/ (email-code sign-in). Trust `infra/local/certs/ca.pem` on the viewing machine if needed.

Visual preview: https://wolf-macro-google:3118/ (append `?theme=dark` for dark mode). Uses the real status components and theme tokens; the switch exercises remounts.

| Theme | Before | After |
| --- | --- | --- |
| Light |  |  |
| Dark |  |  |

Phone: [light](https://raw.githubusercontent.com/macro-inc/macro/pr-assets/8996/after-light-mobile.png), [dark](https://raw.githubusercontent.com/macro-inc/macro/pr-assets/8996/after-dark-mobile.png).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
