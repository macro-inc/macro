---
pr: 5984
title: "fix(agent-session): answer 409, not 500, when a runtime is not attached"
date: 2026-08-27
area: "agent-session"
crates:
  - "agent_session"
paths:
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/agent_session/src/inbound/axum_router/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent-session): answer 409, not 500, when a runtime is not attached

[#5984](https://github.com/macro-inc/macro/pull/5984), merged 2026-08-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Rebase of #5821 onto `main`, resolving the conflict in `crates/agent_session/src/inbound/axum_router.rs`.

Prompting an agent session from the session view answers a bare `500` whenever the bot's runtime is not currently attached:

```
POST https://agent-harness-dev.macro.com/agent-sessions/01a024e0-.../control  ->  500
content-type: text/plain
internal server error
```

`AgentSessionApiError::into_response` maps *every* `AgentSessionError` to `500 "internal server error"`, so `Disconnected` — which is not a failure — is indistinguishable from a server fault. For a self-hosted (lazy-websocket) bot this is the resting state, not an edge case: the daemon dials on a webhook trigger and its bridge ends when the session goes quiet, so any session that has been idle answers 500 to the next prompt.

This maps `Disconnected` to `409 Conflict` with the reason, and logs it at `info` instead of `error`. Everything else keeps its existing mapping (`Forbidden` → 403, `InvalidName` → 400, other domain errors → 500).

## How it was found

buzzbot1 on dev, served by `macrod` with `opencode acp`:

```
15:11:50.373  result -> stopReason end_turn
15:12:50.359  {"type":"event","event":"disconnected"}   <- bridge ended, 60s idle
15:23:44      POST .../control -> 500 internal server error
```

## Prevention

- `cargo test -p agent_session` including the two cases asserting `Disconnected` → 409 (status + body) and other domain errors → 500
- `cargo clippy -p agent_session --all-targets` clean, `cargo fmt`


<div><a href="https://cursor.com/agents/bc-67d61d24-67ca-4792-b58b-7d0072502f82?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-67d61d24-67ca-4792-b58b-7d0072502f82&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
