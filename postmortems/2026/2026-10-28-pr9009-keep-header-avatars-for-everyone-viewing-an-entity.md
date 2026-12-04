---
pr: 9009
title: "fix(presence): keep header avatars for everyone viewing an entity"
date: 2026-10-28
area: "presence"
crates:
  - "agent_harness_service"
  - "connection_gateway"
  - "web"
paths:
  - "apps/web/src/lib/core/signal/tabFocus.ts"
  - "apps/web/src/lib/core/state/liveIndicators.test.ts"
  - "apps/web/src/lib/queries/messages/tests/subscription.test.ts"
  - "apps/web/src/lib/service-clients/service-connection/client.ts"
  - "services/agent_harness_service/src/cognition/api/context/test.rs"
  - "services/connection_gateway/AGENTS.md"
  - "services/connection_gateway/src/model/connection.rs"
  - "services/connection_gateway/src/model/connection/tests.rs"
  - "services/connection_gateway/src/service/connection.rs"
  - "services/connection_gateway/src/service/connection/test.rs"
  - "services/connection_gateway/src/service/dynamodb.rs"
  - "services/connection_gateway/src/service/tracker.rs"
severity: user-facing
source: backfilled
---

# fix(presence): keep header avatars for everyone viewing an entity

[#9009](https://github.com/macro-inc/macro/pull/9009), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Header presence avatars (`BlockLiveIndicators`) often leave out people who are actively viewing or editing the same document. I traced the pipeline (`useEntitySubscription` → gateway `track_entity` open/ping/close → `user_tracking_change` → `liveIndicators` store → header avatars) against a week of the presence telemetry from #7231:

- **Heartbeat gated on window focus.** 11,352 `presence.heartbeat_lapsed` events: 7,713 from hidden tabs (expected), 3,636 from tabs that were **visible but unfocused** (almost all web, desktop Chrome on macOS), and 3 from focused tabs. Someone reading a doc beside the window they're typing in, or on a second monitor, stops pinging. The gateway drops them after 60 s.
- **Clock-skew wrap in the gateway.** `is_active_in_threshold` computed `now - last_ping` as an unchecked `u64`. Instances stamp `last_ping` with their own clocks, so a fresh ping read on an instance whose clock lags wraps to a huge age in release builds, and the viewer is filtered out of the list.
- **A ping can't recover a lost `open`.** A ping for a row that is gone fails its `attribute_exists` condition silently (`.ok()`). The viewer then stays invisible until they reopen the entity. That happens if the open's write failed (its error is also swallowed) or the row was cleared under a live connection.
- **Eventually consistent read.** The list sent right after an open or close came from an eventually consistent DynamoDB query, which could miss the write that triggered it.

Checked and ruled out:
- **Store reactivity (#7784).** `unwrap(indicatorStore[id])` reads the tracked property before unwrapping, and setting an array replaces the value instead of merging into it. The avatars do re-render; the new store test covers it.
- **"Close on another tab removing the user".** Rows are keyed by `(entity, connection_id)` and each tab has its own socket. Splits within a tab share one ref-counted subscription.
- **Split reuse missing an open.** The memoized target closes and reopens on entity change.
- **Reconnects.** `useReopenTrackedEntitiesOnReconnect` replays opens before the socket buffer flushes.

MACRO-019f713c-ed71-729d-8fc2-41bfa6d7268f
MACRO-01a16fd9-7c26-7e26-8a9e-de077a9fa528

## Fix

- `apps/web/.../service-connection/client.ts`, `core/signal/tabFocus.ts`: the entity heartbeat and the catch-up ping now follow page **visibility** (`isTabVisible`), not window focus. **Decision:** a document on screen counts as "looking at it", even when focus is in another window. Hidden tabs still lapse after 60 s as before.
- `connection_gateway` `model/connection.rs`: the activity check uses `saturating_sub` through a pure `is_active_at(now)`, so a ping stamped slightly in the future counts as fresh.
- `connection_gateway` `service/connection.rs`, `service/dynamodb.rs`: `update_last_entity_ping` returns `None` for a missing row, and `refresh_connection_entity` writes the row back with a `warn!`, so presence heals on the next 20 s heartbeat. `get_entries_by_entity` uses `consistent_read(true)`.
- Tests: heartbeat in a visible, unfocused tab (fails on the old focus gate), store re-render per entity, clock-skew/expiry/never-pinged activity, and a ping re-creating a missing row.
- `services/connection_gateway/AGENTS.md`: documents the presence rules.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/state/liveIndicators.test.ts`
- `apps/web/src/lib/queries/messages/tests/subscription.test.ts`
- `services/connection_gateway/src/model/connection/tests.rs`

## Prior art

_not recorded_
