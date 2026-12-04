---
pr: 11676
title: "fix(mentions): list people when the local cache does not answer"
date: 2026-11-21
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/components/MentionLoadingRows.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/core/context/quickAccess/person-list.ts"
  - "apps/web/src/lib/core/context/quickAccess/types.ts"
  - "apps/web/src/lib/queries/contacts/directory-query.ts"
  - "apps/web/src/lib/queries/contacts/directory-window-lifecycle.test.tsx"
  - "apps/web/src/lib/queries/contacts/directory.test.ts"
  - "apps/web/src/lib/queries/contacts/directory.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(mentions): list people when the local cache does not answer

[#11676](https://github.com/macro-inc/macro/pull/11676), merged 2026-11-21.

## Symptom

The mention menu could wait on local contacts for seconds and then drop People without a retry or results.

## Root cause

The directory read waited for the cache, and restarting the read could clear the visible failure while it was pending.

## Fix

Give the mention menu a local read budget and fall back to a server page for a late or failed first read. Delay loading rows and retain the recoverable People section during retries.

## How it was found

_not recorded_

## Prevention

Cover fallback and lifecycle in `useUsersMention.test.ts`, `directory-window-lifecycle.test.tsx`, and `directory.test.ts`.

## Prior art

- [#11245](https://github.com/macro-inc/macro/pull/11245): preserved People rows during mention menu loading.
