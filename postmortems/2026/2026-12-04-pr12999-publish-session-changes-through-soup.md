---
pr: 12999
title: "fix(agent-sessions): publish session changes through Soup"
date: 2026-12-04
area: "agent-sessions"
crates:
  - "agent_session"
  - "agent_session_realtime"
  - "complete_graph"
  - "entity_access"
  - "graphql_soup"
  - "soup_realtime"
  - "soup_sync_stream"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/queries/agent-session/list-sync.test.ts"
  - "apps/web/src/lib/queries/agent-session/list-sync.ts"
  - "apps/web/src/lib/queries/agent-session/realtime-protocol.ts"
  - "apps/web/src/lib/queries/agent-session/session-metadata-sync.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup-updates.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/Cargo.toml"
  - "crates/agent_session/src/domain/audience.rs"
  - "crates/agent_session/src/domain/audience/test.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/service/test.rs"
  - "crates/agent_session/src/domain/session_list_realtime.rs"
  - "crates/agent_session/src/outbound/connection_gateway_realtime.rs"
  - "crates/agent_session/src/outbound/connection_gateway_realtime/test.rs"
  - "crates/agent_session/src/outbound/postgres/test.rs"
  - "crates/agent_session_realtime/src/outbound/redis_stream/publisher.rs"
  - "crates/complete_graph/AGENTS.md"
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/complete_graph/src/schema/test/soup_patches.rs"
  - "crates/entity_access/AGENTS.md"
  - "crates/entity_access/src/domain/service.rs"
  - "crates/graphql_soup/AGENTS.md"
  - "crates/graphql_soup/src/objects.rs"
  - "crates/graphql_soup/src/resolvers.rs"
  - "crates/graphql_soup/src/resolvers/test.rs"
  - "crates/soup_realtime/AGENTS.md"
  - "crates/soup_realtime/README.md"
  - "crates/soup_realtime/src/outbound/agent_sessions.rs"
  - "crates/soup_realtime/src/outbound/agent_sessions/test.rs"
  - "crates/soup_sync_stream/src/catalog/test/client_queries.json"
severity: user-facing
source: written
---

# fix(agent-sessions): publish session changes through Soup

[#12999](https://github.com/macro-inc/macro/pull/12999), opened for review.

## Symptom

Session names and other list metadata could stay stale across clients. A
viewer connected after a gap in the Soup stream could keep stale rows until a
later event or refresh. A hard-deleted session could remain listed during a
Soup outage.

## Root cause

Ordinary session changes originally depended on a gateway event and a primary
row read. The Soup publisher was wired to work registration. After the
lifecycle publisher expanded coverage, the subscription still had no way to
confirm registration before rereading rows missed during a disconnect.
Unranked patch selections also carried a score that belongs to ranked reads.

## Fix

Use the session lifecycle publisher for Soup and retry transient metadata
publication failures twice. Hydrate targeted updates for each recipient and
omit the ranked score from realtime writes. Send a gateway tombstone to the
pre-delete audience after commit. Start the scoped reconnect reread once the
Soup subscriber has registered.

## How it was found

An audit of cache bypasses found the gateway-driven row reads. Review traced
the gap between websocket connection acknowledgement and delivery to the
registered subscriber. CI also caught the extra registration frame in patch
tests and a stale server catalog fixture.

## Prevention

Backend tests cover the registration frame, publication retries, recipient
access, and deletion ordering. Web tests cover reconnect timing, the gateway
fallback, ranked score preservation, and the server catalog query fixture.

## Prior art

- [#13182](https://github.com/macro-inc/macro/pull/13182) added session lifecycle
  and metadata publication for Soup lists.
- [#8755](https://github.com/macro-inc/macro/pull/8755) established the primary
  session row read as a fallback when a replica can still serve older state.
- [#6891](https://github.com/macro-inc/macro/pull/6891) scoped session-triggered
  refreshes to dependent queries after broad invalidation caused repeated reads.
