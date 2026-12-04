---
pr: 6818
title: "fix(web): make mention chips clickable inside the agent and chat composers"
date: 2026-09-23
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/AgentSessionMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/AgentSessionMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ContactMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/Snapshot.tsx"
  - "apps/web/src/lib/core/util/useSplitNavigationHandler.test.tsx"
  - "apps/web/src/lib/core/util/useSplitNavigationHandler.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(web): make mention chips clickable inside the agent and chat composers

[#6818](https://github.com/macro-inc/macro/pull/6818), merged 2026-09-23.

## Symptom

Clicking an `@` mention chip inside the agent input box on Home or the Agents page did nothing.

## Root cause

Mention decorators (`DocumentMention`, `AgentSessionMention`, `PullRequestMention`, `ContactMention`, `Snapshot`) wired their open-on-click through `useSplitNavigationHandler`, which returns Solid's delegated `onClick` / `onMouseDown`. Solid delegates those to `document`, but `MarkdownShell` (the editable editor wrapper used by `ChatComposer` on Home/Agents and by the agent block's `AgentInput`) calls `stopPropagation()` on `click` and `mousedown` at its wrapper element, so the delegated handlers never ran. `SkillSlashText` had already worked around this for `/skill` mentions with a native `on:click`; the other chips never got the same treatment.

## Fix

- Add `useNativeSplitNavigationHandler` next to `useSplitNavigationHandler`: same behavior (block the mousedown default, open on click), attached as native `on:mousedown` / `on:click` listeners so they fire on the chip itself, ahead of the shell.
- Use it in the mention decorators that render inside editors. `useSplitNavigationHandler` is unchanged for its non-editor call sites.
- Tests: `useSplitNavigationHandler.test.tsx` proves the delegated variant never fires through a propagation-stopping shell while the native one does; `AgentSessionMention.test.tsx` drops its mock of the handler and adds a case that clicks the chip through such a shell.
- App agent guide: note that clicking a chip in the composer opens the item in a new split without sending.

## How it was found

_not recorded_

## Prevention

- `just check` passes; `bun run check` (tsc + biome) passes; 94 tests pass across the decorator, split-handler, PR chip, and activity opener suites.
- Reproduced the bug on the original code in the local stack (Home and Agents composers: nothing opened), then verified with the fix that the chip opens the document in a new split on both pages.

[Before: clicking the chip on Home opened nothing](https://cursor.com/agents/bc-c3c45130-5429-403c-8e87-cdab9451e37f/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fbefore_fix_home_chip_click_nothing_opens.webp)
[After: clicking the chip on Home opens the document in a new split](https://cursor.com/agents/bc-c3c45130-5429-403c-8e87-cdab9451e37f/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fafter_fix_home_chip_click_opens_document.webp)
[After: clicking the chip on the Agents page opens the document in a new split](https://cursor.com/agents/bc-c3c45130-5429-403c-8e87-cdab9451e37f/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fafter_fix_agents_chip_click_opens_document.webp)
[mention_chip_click_opens_document_home_and_agents.mp4](https://cursor.com/agents/bc-c3c45130-5429-403c-8e87-cdab9451e37f/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmention_chip_click_opens_document_home_and_agents.mp4)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-c3c45130-5429-403c-8e87-cdab9451e37f?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-c3c45130-5429-403c-8e87-cdab9451e37f&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
