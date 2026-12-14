---
pr: 1509
title: "fix(agent-session): auto-accept answers permission requests with allow once"
date: 2026-12-14
area: "agent-session"
crates:
  - "agent_session"
paths:
  - "crates/ai/sessions/agent_session/core/src/session/session.rs"
  - "crates/ai/sessions/agent_session/core/src/session/tests.rs"
  - "docs/design/acp-elicitation.md"
  - "postmortems/2026/2026-12-14-pr1509-auto-accept-answers-permission-requests-with-allow-once.md"
severity: user-facing
source: written
---

# fix(agent-session): auto-accept answers permission requests with allow once

[#1509](https://github.com/macro-inc/macro-internal/pull/1509).

## Symptom

Claude Code run through Macro with permissions auto-accepted printed "Allowed for this session only. Git tracks .claude/settings.local.json, so the rule isn't saved there." on every tool call, in a repository that tracks that file.

## Root cause

Under `PermissionPolicy::AutoAccept`, `on_permission_request` selected the request's `AllowAlways` option before its `AllowOnce` option. Claude Code then tried to save an always-rule to `.claude/settings.local.json`, refused because git tracks the file, warned, and asked again on the next call, which was answered "always" again.

## Fix

Auto-accept now selects `AllowOnce`, falling back to `AllowAlways` only when no allow-once option is offered. Auto-accept answers every later request itself, so the agent has nothing to remember. The macrod permission plan is unchanged: it presses Claude Code's native "always" only when the client explicitly chooses it.

## How it was found

The warning text named the always-rule; reading the auto-accept branch in `session.rs` showed it picks always first.

## Prevention

`auto_accept_prefers_allow_once_so_nothing_is_persisted` and `auto_accept_falls_back_to_allow_always` in the session tests pin the choice; the first fails without the fix.

## Prior art

- #6194 (gate permission bypass and unify pending interactions): introduced auto-accept preferring always so the agent would not block; auto-accept answers every request, so allow once does not block either.
