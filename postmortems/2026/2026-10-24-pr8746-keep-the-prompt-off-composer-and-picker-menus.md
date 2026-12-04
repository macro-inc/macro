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
source: backfilled
---

# fix(notifications): keep the prompt off composer @ and picker menus

[#8746](https://github.com/macro-inc/macro/pull/8746), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Enable Browser Notifications prompt covered the top rows of a composer's @ menu on phones: the menu opens upward from the composer, over the spot where the prompt floats. The prompt only steps aside for dialog layers and surfaces marked `data-holds-prompts` (#8707, #8718, #8735, #8736), and composer typeahead menus are neither, since they render a plain portaled panel with no role.

Following those PRs, the composer's typeahead and picker menus now mark their roots `data-holds-prompts`: `@` mentions, `:` emoji, `/` actions, skills and agent commands, snippets, tags, the inline follow-up menu and the GIF picker. While one is open the prompt waits, on phones and desktop (where it otherwise sits in the bottom-right corner, under a document comment composer's @ menu for example), and it comes back when the menu closes. A marked menu is never inside an inert pane, so the existing `:not([inert])` guard is unaffected.

Left as they are: dropdown menus such as the composer's Add menu (their own role; on phones they open as sheets, which already hide the prompt) and the selection toolbars (format, link, table, equation), which float next to selected text rather than opening upward from a composer.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
