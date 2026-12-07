---
pr: 9397
title: "fix(channels): restore message edit controls"
date: 2026-11-02
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/InlineMessageEditor.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): restore message edit controls

[#9397](https://github.com/macro-inc/macro/pull/9397), merged 2026-11-02.

## Symptom

Editing a channel message or thread reply offered Send without attachment or discard controls.

## Root cause

The shared `MessageEditorContent` rendered only the submit action in the edit footer.

## Fix

`apps/web/src/features/channel/Channel/InlineMessageEditor.tsx` adds the attachment picker and Discard Edit action. The attachment control uses the native media picker on iOS.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
