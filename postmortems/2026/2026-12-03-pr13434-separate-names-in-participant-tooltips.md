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
source: enriched
---

# fix(sharing): separate names in participant tooltips

[#13434](https://github.com/macro-inc/macro/pull/13434), merged 2026-12-03.

## Symptom

Participant names in a group conversation's Share tooltip ran together, and its shortened name did not make the full list available from the keyboard.

## Root cause

`GroupChannelLabel` in `ShareButton.tsx` joined names with newlines that HTML collapsed and used a nonfocusable span.

## Fix

`GroupChannelLabel` joins names with commas and displays them in a compact wrapping tooltip. The shortened name can receive focus so keyboard users can open the tooltip.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
