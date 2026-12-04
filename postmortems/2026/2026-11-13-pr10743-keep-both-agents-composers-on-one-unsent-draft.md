---
pr: 10743
title: "fix(agents): keep both Agents composers on one unsent draft"
date: 2026-11-13
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/ChatComposer.test.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/agents-view/primitives/composer-draft.test.ts"
  - "apps/web/src/features/agents-view/primitives/composer-draft.ts"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/block-agent/primitives/session-composer-draft.test.ts"
  - "apps/web/src/features/block-agent/primitives/session-composer-draft.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): keep both Agents composers on one unsent draft

[#10743](https://github.com/macro-inc/macro/pull/10743), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

On a phone, the Agents list's composer and the Agents composer page each wrapped the same stored draft in their own signal. The list's composer stays mounted while the page composer holds the bottom slot. When the list came back, its editor re-applied its older copy and wrote it over the text typed on the page, so going Back to the list and returning lost the newer text.

Desktop has the same split: a list view's AI input next to an Agents split kept its own copy, and whichever composer was typed in last won after a reload. Attachments drifted the same way: a file removed on the page stayed on the list composer, and a send from there would have included it.

## Fix

`primitives/composer-draft.ts` keeps one copy of each stored draft (the text signal and the attachment tracker), shared by every composer mounted on that key and counted by holder. When the last holder unmounts, the copy is disposed, so the next mount reads storage again, as before. Composers without a signed-in identity keep a private in-memory copy, as before.

This follows the module-level persisted signal that keeps markdown wide mode in step across split panes (`block-md/wide-mode.ts`), keyed per draft and released when unused.

```
before                                    after
page -> signal A -+                       page -+
                  +-> localStorage              +-> shared copy -> localStorage
list -> signal B -+   (last write wins)   list -+
```

Sharing means a change made in one composer is imported into the other's editor. The editor then reports it back as its own markdown export, which is not always identical (a code block drops trailing blank lines). `ChatComposer` now skips reporting markdown it just applied from its host, and the export it reports while connecting, so that echo can't rewrite the draft under the composer being typed in. `MarkdownShell`'s controlled `value` path already suppresses host updates the same way.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/components/ChatComposer.test.tsx`
- `apps/web/src/features/agents-view/primitives/composer-draft.test.ts`
- `apps/web/src/features/agents-view/views/NewChatPage.test.tsx`
- `apps/web/src/features/block-agent/primitives/session-composer-draft.test.ts`

## Prior art

_not recorded_
