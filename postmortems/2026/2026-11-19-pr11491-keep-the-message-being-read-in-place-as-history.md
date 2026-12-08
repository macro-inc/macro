---
pr: 11491
title: "fix(external-chat): keep the message being read in place as history loads above"
date: 2026-11-19
area: "external-chat"
crates:
  - "web"
paths:
  - "apps/web/src/features/external-chat/AGENTS.md"
  - "apps/web/src/features/external-chat/views/external-chat-view.tsx"
  - "apps/web/src/lib/core/util/scrollAnchor.test.ts"
  - "apps/web/src/lib/core/util/scrollAnchor.ts"
  - "apps/web/tests/functional/whatsapp-linked.spec.ts"
severity: user-facing
source: enriched
---

# fix(external-chat): keep the message being read in place as history loads above

[#11491](https://github.com/macro-inc/macro/pull/11491), merged 2026-11-19.

## Symptom

In a linked conversation, loading older history could push the message being read down by the height of the inserted rows.

## Root cause

The scroll correction effect read `scrollHeight` before Solid's `<For>` inserted the new rows.

## Fix

`external-chat-view.tsx` records the first visible message while the reader is scrolled up and uses a `ResizeObserver` to restore its position after layout. `scrollAnchor.ts` supplies the shared anchor helpers.

## How it was found

A functional fixture measured 32 rendered rows when the data already contained 42, with the height increasing after the effect.

## Prevention

`apps/web/src/lib/core/util/scrollAnchor.test.ts` and `apps/web/tests/functional/whatsapp-linked.spec.ts` exercise anchoring while rows are added.

## Prior art

None found.
