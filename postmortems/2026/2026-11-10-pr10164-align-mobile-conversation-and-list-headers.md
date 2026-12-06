---
pr: 10164
title: "fix(whatsapp): align mobile conversation and list headers"
date: 2026-11-10
area: "whatsapp"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/tests/SplitPanel-frame-close.test.tsx"
  - "apps/web/src/components/app/split-layout/tests/SplitPanel-header-targets.test.tsx"
  - "apps/web/src/features/external-chat/AGENTS.md"
  - "apps/web/src/features/external-chat/components/chat-header.tsx"
  - "apps/web/src/features/external-chat/external-chat-entry.tsx"
  - "apps/web/src/features/external-chat/views/external-chat-view.tsx"
  - "apps/web/src/features/external-view/external-view-skeleton.tsx"
  - "apps/web/src/features/external-view/external-view.tsx"
  - "apps/web/src/features/external-view/route-views.tsx"
  - "apps/web/tests/functional/whatsapp-linked/fixture.tsx"
  - "apps/web/tests/functional/whatsapp-linked/split-header-fixture.tsx"
  - "docs/agent-guide/external.md"
severity: user-facing
source: enriched
---

# fix(whatsapp): align mobile conversation and list headers

[#10164](https://github.com/macro-inc/macro/pull/10164), merged 2026-11-10.

## Symptom

On touch, open external conversations used different back and action chrome from Channels. The account list also reserved empty header space.

## Root cause

The external chat rendered a padded in-flow top bar, and `SplitPanel` did not distinguish the account page from its nested conversation route.

## Fix

Create touch header islands in `external-chat/components/chat-header.tsx` and keep the in-flow bar for desktop. Reserve the nested chat inset during loading and omit the split header on the account list.

## How it was found

_not recorded_

## Prevention

`SplitPanel-frame-close.test.tsx` and `SplitPanel-header-targets.test.tsx` cover route-specific split chrome. The linked chat fixture exercises its mobile header.

## Prior art

None found.
