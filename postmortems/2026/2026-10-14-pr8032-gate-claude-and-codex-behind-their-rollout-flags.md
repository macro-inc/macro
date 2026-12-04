---
pr: 8032
title: "fix(agents): gate @claude and a teammate behind their rollout flags"
date: 2026-10-14
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Input/tests/input-slots.test.tsx"
  - "apps/web/src/features/channel/use-agent-mention-users.test.ts"
  - "apps/web/src/features/channel/use-agent-mention-users.ts"
  - "apps/web/src/features/property/queries/agent-assignees.test.ts"
  - "apps/web/src/features/settings/Harness.test.tsx"
  - "apps/web/src/features/settings/Harness.tsx"
  - "apps/web/src/lib/core/claude/flag.ts"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "docs/AGENT_GUIDE/channels.md"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(agents): gate @claude and a teammate behind their rollout flags

[#8032](https://github.com/macro-inc/macro/pull/8032), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

An external customer mentioned `@Claude` in their support channel and got a Claude Cloud Agent session. Claude is supposed to be flagged off: the `claude-cloud` PostHog flag has been **inactive since Sep 27** (and even its condition is `@macro.com` only).

No flag was turned on. #6510 (Sep 18) deliberately made `@claude` and `@codex` "available to everyone before setup". It dropped the rollout checks from the composer mention list and from the Settings → Runtimes connection cards. So the `claude-cloud` flag only controlled runtime/model discovery in Settings → Agents, and switching it off never hid the mention. `@codex` has the same problem: `enable-codex-agents` targets `@macro.com` only, but `useCodexAgentsAccess` has had no production callers since #6510 (PostHog last evaluated the flag on Sep 24).

## Fix

- **Claude** (first commit): `@claude` in every message composer, Claude as a task agent assignee, and the Claude card in Settings → Runtimes now require `claude-cloud`. Outside the rollout, Claude is also dropped from supplied participants and channel bots, the same way `@cursor` is. That matters in threads where Claude has already replied. The new `useClaudeAgentsAccess` mirrors `useCursorAgentsAccess`.
- **Codex** (second commit, separate so it can be dropped): the same surfaces require `useCodexAgentsAccess` again (`enable-chat-v3-agents` && `enable-codex-agents`), restoring what was there before #6510.
- The agent guide (`channels.md`, `surfaces.md`) now describes the per-agent rollouts.

Nothing changed in PostHog. Both flags already have the intended state, and this makes the UI respect them.

## How it was found

_not recorded_

## Prevention

- New tests fail on the old code and pass with the fix: the mention roster with Claude/Codex as existing participants, the composer mention list, and the Settings card (hidden off, shown on).
- Full `apps/web` vitest suite: 1772 files / 15419 tests pass. `bun run type-check` and `CHECK_BASE=origin/main just check` are clean.
- Browser check on the local stack, where `claude-cloud` and `enable-codex-agents` resolve off and Cursor/agents resolve on: the `@` menu lists only Macro and Cursor as agents (`@cla` and `@cod` return no results), and Settings → Runtimes shows only Macro Agent and Cursor.

[Mention menu with the Claude and Codex flags off](https://cursor.com/agents/bc-a4cfe8de-a786-4b79-917f-a468f289420b/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmention_menu_flags_off.png)
[Runtimes settings with the Claude and Codex flags off](https://cursor.com/agents/bc-a4cfe8de-a786-4b79-917f-a468f289420b/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fruntimes_flags_off.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-a4cfe8de-a786-4b79-917f-a468f289420b?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-a4cfe8de-a786-4b79-917f-a468f289420b&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
