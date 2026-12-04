---
pr: 13352
title: "fix(agents): open the agent commands menu from Android keyboards"
date: 2026-12-03
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/agent-commands/agentCommandsPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/tests/mentionTrigger.test.ts"
severity: user-facing
source: backfilled
---

# fix(agents): open the agent commands menu from Android keyboards

[#13352](https://github.com/macro-inc/macro/pull/13352), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

In the agent composer, typing `/` should open the agent commands menu. It never opened on Android: the plugin listened for a `keydown` whose key is `/`, and Android software keyboards report typed characters as an `Unidentified` key (keyCode 229).

## Fix

- `agentCommandsPlugin` opens the menu through `registerInlineMenuTrigger`, the helper the actions, skills, mention, emoji, snippet and tag menus already use. The helper opens on the `/` keydown and, when that keydown didn't arrive, on the `beforeinput` that inserts `/`. Desktop and iOS typing still take the keydown path, and `validTriggerPosition` still decides where `/` stays literal.
- The trigger callback returns `dispatchCommand`'s result, so it already fits the `() => boolean` callback that #13334 gives the helper.
- The agent commands menu joins the software-keyboard trigger cases in `tests/mentionTrigger.test.ts`. Its two software-keyboard cases fail on `main` and pass with this change.

On a page running this plugin on an Android emulator, typing `/` on Gboard into an empty composer now opens the menu and filters it. After existing text, on `main`'s helper the menu opens but the `/` lands just before the search instead of inside it. Every inline menu does this today, and #13334 fixes it in the shared helper. With that helper, the same typing produces a correct `/re` search.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/tests/mentionTrigger.test.ts`

## Prior art

_not recorded_
