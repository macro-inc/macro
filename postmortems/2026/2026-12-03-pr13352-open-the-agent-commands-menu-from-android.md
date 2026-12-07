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
source: enriched
---

# fix(agents): open the agent commands menu from Android keyboards

[#13352](https://github.com/macro-inc/macro/pull/13352), merged 2026-12-03.

## Symptom

Typing a slash on an Android software keyboard did not open the agent commands menu.

## Root cause

The plugin depended on a slash `keydown`, while the software keyboard reported the key as unidentified.

## Fix

In `agentCommandsPlugin.ts`, the menu uses `registerInlineMenuTrigger` so the shared input fallback can detect slash insertion. Physical-keyboard triggering still uses the same helper.

## How it was found

_not recorded_

## Prevention

`LexicalMarkdown/tests/mentionTrigger.test.ts` adds the agent commands plugin to the software-keyboard cases.

## Prior art

None found.
