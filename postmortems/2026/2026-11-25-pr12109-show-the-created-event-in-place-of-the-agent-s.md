---
pr: 12109
title: "fix(calendar): show the created event in place of the agent's draft"
date: 2026-11-25
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-reviews/views/review-stack.test.tsx"
  - "apps/web/src/features/agent-reviews/views/review-stack.tsx"
  - "apps/web/src/features/calendar/browser-test/tool-preview.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/tool-preview.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/EventPreview.css"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/EventPreview.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/event-preview-model.test.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/event-preview-model.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(calendar): show the created event in place of the agent's draft

[#12109](https://github.com/macro-inc/macro/pull/12109), merged 2026-11-25.

## Symptom

An approved calendar draft preview could show both the original outlined draft and the created event.

## Root cause

The preview added the synthetic draft to every set of fetched occurrences without receiving the created event's ID.

## Fix

Pass the result event ID from `review-stack.tsx` to the composer and preview. When the occurrence appears, omit the draft and emphasize the actual event using its fill.

## How it was found

_not recorded_

## Prevention

`review-stack.test.tsx` and `calendar/event-preview-model.test.ts` cover confirmed event replacement.

## Prior art

None found.
