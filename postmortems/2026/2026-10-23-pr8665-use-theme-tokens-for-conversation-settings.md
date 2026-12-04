---
pr: 8665
title: "fix(agents): use theme tokens for conversation settings"
date: 2026-10-23
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Tabs.tsx"
  - "apps/web/src/features/agents-view/agents-view.css"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): use theme tokens for conversation settings

[#8665](https://github.com/macro-inc/macro/pull/8665), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

Conversation settings kept fixed neutral backgrounds when switching themes. The drawer also needs a subtle tint so its lower lip stays visible against the page.

## Fix

- Use theme tokens for the composer drawer, Chat/Code track, and selected segment.
- Preserve the lower-lip contrast and document verification with colored light and dark themes.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
