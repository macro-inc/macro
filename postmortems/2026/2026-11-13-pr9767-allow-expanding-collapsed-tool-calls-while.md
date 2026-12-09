---
pr: 9767
title: "fix(agents): allow expanding collapsed tool calls while generating"
date: 2026-11-13
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-agent/CHANNEL_BLOCK_NOTES.md"
  - "apps/web/src/features/block-agent/browser-test/session.ts"
  - "apps/web/src/features/block-agent/browser-test/transcript.browser.e2e.ts"
  - "apps/web/src/features/block-agent/browser-test/transcript.html"
  - "apps/web/src/features/block-agent/browser-test/transcript.tsx"
  - "apps/web/src/features/block-agent/component/Transcript.tsx"
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channel/Channel/tests/thread-list-hold.test.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): allow expanding collapsed tool calls while generating

[#9767](https://github.com/macro-inc/macro/pull/9767), merged 2026-11-13.

## Symptom

Opening a tool group while an agent reply streamed could lose the click or scroll the expanded group away.

## Root cause

The virtualized transcript re-pinned its end as rows grew while it was close to the bottom.

## Fix

Enable `holdOnDisclosure` from `Transcript.tsx` and have `ThreadList.tsx` suspend bottom pinning when a disclosure press starts. Release the hold on intentional navigation or when scrolling to the end.

## How it was found

Desktop and phone browser regressions reproduced the missed press and the group scrolling away.

## Prevention

Add browser streaming coverage in `transcript.browser.e2e.ts` and hold behavior tests in `features/channel/Channel/tests/thread-list-hold.test.tsx`.

## Prior art

None found.
