---
pr: 10608
title: "fix(agents): track only the prompt when a queued row applies a snapshot"
date: 2026-11-16
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/AgentComposer.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentComposer.tsx"
  - "apps/web/src/features/block-agent/context/create-queue-controller.ts"
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.test.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.tsx"
  - "apps/web/src/features/changes/debug/Gallery.tsx"
severity: user-facing
source: enriched
---

# fix(agents): track only the prompt when a queued row applies a snapshot

[#10608](https://github.com/macro-inc/macro/pull/10608), merged 2026-11-16.

## Symptom

Editing a queued prompt after another user's change could drop retyped text or submit an unnecessary markup-only edit.

## Root cause

The server-snapshot effect in `QueuedPrompts.tsx` subscribed to the editor's own change signal. When it reran inside a Lexical update listener, the editor readback could still be stale.

## Fix

Track only the server prompt in the snapshot effect and ignore the pre-save snapshot until the accepted edit is echoed. Return save acceptance from the queue controller so a refused edit restores the server text and can be resent.

## How it was found

_not recorded_

## Prevention

`QueuedPrompts.test.tsx` covers snapshot application, stale echoes, and resending a refused edit.

## Prior art

- [#10587](https://github.com/macro-inc/macro/pull/10587): an earlier fix to the queued prompt editing flow that this change follows.
