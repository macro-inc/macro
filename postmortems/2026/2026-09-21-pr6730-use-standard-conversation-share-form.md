---
pr: 6730
title: "fix(agents): use standard conversation share form"
date: 2026-09-21
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): use standard conversation share form

[#6730](https://github.com/macro-inc/macro/pull/6730), merged 2026-09-21.

## Symptom

Owners sharing an agent conversation encountered a separate form from the standard recipient-and-message flow.

## Root cause

`ShareButton.tsx` rendered the owner-only helper copy and restricted controls based on item type.

## Fix

Use forward permission to gate the restricted controls in the mobile drawer and desktop share modal. Owners get the standard form and non-owners see the owner-only information.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx` for the conversation share behavior.

## Prior art

None found.
