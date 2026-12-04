---
pr: 8559
title: "fix(agents): keep unused sessions from looking recently used"
date: 2026-10-22
area: "agents"
crates:
  - "agent_session"
  - "web"
paths:
  - ".sqlx/query-265245f95b854dbac23d906259e3e8fb35df38a08bdf76f51d610732cf4cda10.json"
  - ".sqlx/query-32f055c134bee588dad2e8f1e89f356caf2f96fd7920c6878d263ab9cb485ee1.json"
  - ".sqlx/query-371919c2f02efd5c97e1e6984b71befa1b08b98324811df8690ab8cfb93b4db8.json"
  - ".sqlx/query-6e63c4aee5b0f3ac09cfa9ffa74822979b9683912ff2e8e533ed3d500b5a470c.json"
  - ".sqlx/query-748bce7138e61fdc5840510f1b46c6f043da8f4cb23ffefaf61a46899d2a3a85.json"
  - ".sqlx/query-77db98f897600b7d69b0c2f4114e347cd2e98750c39e0fe20f1a1cda6d66721d.json"
  - ".sqlx/query-96629a122c9370cdb5d5eef7a637f95c74c332f4f47d4d806b8858562905572e.json"
  - ".sqlx/query-e43bef5780d459f55a4e668b2f25d138cfd36e145af905f2f24204ba6a3d5aa0.json"
  - ".sqlx/query-f1a226ad1131f5b0684e9252cb6fe31623fb023cd46f1b7297bb55c3e5e463eb.json"
  - "apps/web/src/features/agents-view/core/recent-conversations.ts"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/domain/recovery.rs"
  - "crates/agent_session/src/domain/turn_state.rs"
  - "crates/agent_session/src/domain/turn_state/test.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/recovery.rs"
  - "crates/agent_session/src/outbound/postgres/test.rs"
  - "crates/agent_session/src/outbound/postgres/test/list_activity.rs"
severity: user-facing
source: backfilled
---

# fix(agents): keep unused sessions from looking recently used

[#8559](https://github.com/macro-inc/macro/pull/8559), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Unused agent sessions in Agents view were showing a recent age (described as "2 mins ago" / `2m`) even when nobody had opened or used them. The list reads Soup `updatedAt`, which is `agent_session.modified_at`. Harness claim/release, stale recovery, ACP session id writes, and system events (`acp_ready`, `disconnected`) all stamped that column, so a replica reclaim or idle disconnect made many idle rows look just-used.

MACRO-3964

## Fix

List recency stays on `modified_at`. Only open turn work moves it:

```
starting | running | stopping | blocked  → bump
idle | disconnected | claim | release | recovery | acp_ready  → leave alone
```

That matches the existing working-branch rule: repeated infrastructure facts must not reorder the session list. A new `last_activity_at` column was rejected; Soup and Home already sort on `modified_at`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
