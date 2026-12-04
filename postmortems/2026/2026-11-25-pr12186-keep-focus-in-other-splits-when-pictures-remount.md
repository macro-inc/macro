---
pr: 12186
title: "fix(markdown): keep focus in other splits when pictures remount"
date: 2026-11-25
area: "markdown"
crates:
  - "lexical-core"
  - "web"
paths:
  - ".agents/rules/web/lexical-nodes.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/BookingLinkMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownVideo.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/TagMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/bridge.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/fixture.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/regressions.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/media/mediaPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/mentions/mentionsPlugin.ts"
  - "packages/lexical-core/constants.ts"
severity: user-facing
source: backfilled
---

# fix(markdown): keep focus in other splits when pictures remount

[#12186](https://github.com/macro-inc/macro/pull/12186), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

In the desktop app, with a chat pane and a document pane side by side, typing in
the chat composer could move focus into the document with each letter, so the
text landed in the document. It happened while someone else was editing that
document. Task: https://macro.com/app/task/01a21334-64a2-75cd-9742-1685c07edad9

Lexical keeps an editor's selection after the editor loses focus. Any later
update that changes nodes and lacks `skip-dom-selection` (or the `collaboration`
tag) writes that selection back into the page. In Chrome, putting a selection
inside an unfocused contenteditable moves focus into it. The collaboration
provider's own remote updates already skip this. The pictures in the document
did not: whenever a collaborator's edit remounted a picture, `MarkdownImage`
saved its scale on mount (60 ms later, with no tags), and the size it saves on
load carried only `historic`. Until #12127, every remote update remounted every
picture, so this fired on each keystroke of the other person. Since then it
still fires whenever a picture mounts: a collaborator adds, pastes, resizes or
replaces one, or an upload finishes.

## Fix

```
collaborator edit ──▶ picture remounts ──▶ untagged write (scale on mount)
                                              │
            Lexical commit with the document's old caret ──▶ DOM selection
                                              │
                 focus jumps from the composer into the document
```

Writes the person didn't make in this editor now never touch the DOM selection,
and a mount no longer writes at all.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/fuzz/regressions.browser.e2e.ts`

## Prior art

_not recorded_
