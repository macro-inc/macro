---
pr: 8746
title: "fix(notifications): keep the prompt off composer @ and picker menus"
date: 2026-10-24
area: "notifications"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/ActionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/EmojiMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/FloatingGifMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/InlineFollowupMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/SkillsMenu/SkillsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/SnippetsMenu/SnippetsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/TagsMenu.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(notifications): keep the prompt off composer @ and picker menus

[#8746](https://github.com/macro-inc/macro/pull/8746), merged 2026-10-24.

## Symptom

The browser notification prompt could cover the upper rows of composer menus, especially on phones.

## Root cause

The prompt deferred to dialog layers and roots marked `data-holds-prompts`, but plain portaled composer menus provided neither signal.

## Fix

The roots in `ActionsMenu.tsx`, the mention and emoji menus, and other composer pickers now carry `data-holds-prompts`. The prompt waits while one of these menus is open.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8707](https://github.com/macro-inc/macro/pull/8707): Added prompt suppression for popovers and the touch composer.
- [#8718](https://github.com/macro-inc/macro/pull/8718): Extended prompt suppression to email threads and search.
- [#8735](https://github.com/macro-inc/macro/pull/8735): Extended prompt suppression to desktop composers.
- [#8736](https://github.com/macro-inc/macro/pull/8736): Extended prompt suppression to chat and call controls.
