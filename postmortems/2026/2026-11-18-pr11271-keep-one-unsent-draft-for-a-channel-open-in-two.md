---
pr: 11271
title: "fix(channels): keep one unsent draft for a channel open in two tabs"
date: 2026-11-18
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agents-view/primitives/composer-draft.ts"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/attachment-tracker.ts"
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/draft.browser.e2e.ts"
  - "apps/web/src/features/channel/Input/browser-test/draft.tsx"
  - "apps/web/src/features/channel/Input/create-input-commands.ts"
  - "apps/web/src/features/channel/Input/create-input-view.ts"
  - "apps/web/src/features/channel/Input/shared-draft.ts"
  - "apps/web/src/features/channel/Input/tests/attachment-tracker.test.ts"
  - "apps/web/src/features/channel/Input/tests/create-input-view.test.ts"
  - "apps/web/src/features/channel/Input/tests/input-slots.test.tsx"
  - "apps/web/src/features/channel/Thread/ThreadReplyChannelInput.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): keep one unsent draft for a channel open in two tabs

[#11271](https://github.com/macro-inc/macro/pull/11271), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Desktop tabs keep background tabs mounted, and the same channel can be open as its own instance in two tabs. Each channel composer wrapped its stored draft (text and attachments) in a signal of its own over one localStorage key. With a channel open in two tabs, the one typed in last overwrote the other's newer text, a file removed in one tab stayed attached in the other, and a send cleared only the composer it came from, so the other tab still offered the sent text.

In one tab the app can't mount two inputs on one channel draft: a second split refuses an open channel, threads have no pane of their own, and a channel's call tab replaces its messages tab. So desktop tabs are the layout this fixes.

## Fix

- Inputs on one draft key now share one refcounted copy of its text and attachments, as the Agents composers already did (#10743). The registry moved from `agents-view/primitives/composer-draft.ts` to `channel/Input/shared-draft.ts`, and both now use it. `createInputAttachmentTracker` shares by `persistenceKey`, so `Channel` and thread replies get the shared tracker without changes at the call sites.
- `ChannelInput` gives its editor the draft as the controlled `value` of `MarkdownShell` instead of `initialValue`. The shell already imports an outside change and drops its own re-export of it. A change made in the other tab therefore shows at once, and a markdown round trip that isn't lossless (code blocks drop trailing blank lines) is not written back under the tab being typed in. The background tab doesn't send typing signals for these imports either. The editor follows a memo of the draft text only, so other view changes don't re-run that import.
- Send and close now clear the editor before resetting the draft. Otherwise the reset's import would empty the focused editor ahead of the focus-preserving clear that ends iOS dictation first. That clear doesn't count as typing.
- A thread reply that remounts (a virtualized thread scrolling back into view) used to restore the snapshot it reported before unmounting. In a second tab that snapshot can be older than the shared draft, so the reply now restores only snapshots built elsewhere, such as a quote reply or a failed send.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/browser-test/README.md`
- `apps/web/src/features/channel/Input/browser-test/draft.browser.e2e.ts`
- `apps/web/src/features/channel/Input/browser-test/draft.tsx`
- `apps/web/src/features/channel/Input/tests/attachment-tracker.test.ts`
- `apps/web/src/features/channel/Input/tests/create-input-view.test.ts`
- `apps/web/src/features/channel/Input/tests/input-slots.test.tsx`

## Prior art

_not recorded_
