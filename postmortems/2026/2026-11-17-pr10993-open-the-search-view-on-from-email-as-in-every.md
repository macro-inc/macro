---
pr: 10993
title: "fix(email): open the Search view on / from Email, as in every other view"
date: 2026-11-17
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "apps/web/src/features/email-view/use-email-search-hotkeys.test.tsx"
  - "apps/web/src/features/email-view/use-email-search-hotkeys.ts"
  - "apps/web/src/features/settings/Shortcuts.tsx"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(email): open the Search view on / from Email, as in every other view

[#10993](https://github.com/macro-inc/macro/pull/10993), merged 2026-11-17.

## Symptom

Pressing `/` in Email could focus email search or close the open thread instead of opening global Search.

## Root cause

`use-email-search-hotkeys` claimed Slash for email search even when the email list was hidden.

## Fix

Email keeps Cmd/Ctrl+F for its local search and releases Slash to the global Search action. `Shortcuts.tsx` and the email guide reflect that binding.

## How it was found

_not recorded_

## Prevention

`use-email-search-hotkeys.test.tsx` checks which shortcuts Email handles.

## Prior art

- [#10740](https://github.com/macro-inc/macro/pull/10740): Made Slash reach email search while a thread or composer was open.
