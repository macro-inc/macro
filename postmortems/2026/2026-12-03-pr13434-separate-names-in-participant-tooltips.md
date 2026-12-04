---
pr: 13434
title: "fix(sharing): separate names in participant tooltips"
date: 2026-12-03
area: "sharing"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(sharing): separate names in participant tooltips

[#13434](https://github.com/macro-inc/macro/pull/13434), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Group conversation names in the Share dialog's People with access section ran together in a wide tooltip because HTML collapsed the newline separators.

## Fix

- Separate participant names with commas and wrap them in a compact tooltip.
- Make the shortened group name keyboard-focusable so the full names are available without a mouse.
- Document the tooltip behavior in the web guidance and agent-session guide.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
