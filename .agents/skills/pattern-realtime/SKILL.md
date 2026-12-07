---
name: pattern-realtime
description: "How live updates reach open clients here — connection gateway pushes, Soup realtime patches from Kafka, GraphQL subscriptions fed by Kafka or Redis Streams, and document sync sockets. Load before making a view update live, adding a push message, subscription, or websocket path, or when a change made elsewhere doesn't appear until reload."
---

# Realtime pattern

Pick the path by what the client shows:

| Client shows | Path | Start at |
| --- | --- | --- |
| A Soup list or entity (Home, Recent, channels, tasks, email rows) | Domain publishes a Kafka event → `soup_realtime` maps it to recipient-targeted patches on `macro.soup` → the client's `soupUpdates` subscription applies them to the normalized cache | `crates/search/soup/soup_realtime/inbound/src/kafka_consumer.rs` |
| A feature-specific refresh or notification ("refetch calendar", a call event) | `connection_gateway_client` pushes to the user's connection-gateway socket | `crates/clients/services/connection_gateway_client/src/client.rs` |
| A live log or feed for one open view (agent session log) | Writer appends to a Redis Stream; a per-process consumer fans out to GraphQL subscribers | `crates/ai/sessions/agent_session_realtime`, `crates/graphql/complete_graph/src/realtime.rs` |
| A per-process feed of a Kafka topic (activity) | Ungrouped Kafka consumer at `Latest`, commits nothing | `crates/search/feeds/activity/inbound/src/activity_topic_consumer.rs` |
| Collaborative document content | Loro sessions in sync-service (Cloudflare Durable Objects), reached through DSS `/sync/ws` | [sync router](../../../docs/architecture/sync-router.md), [`pattern-collab-surface`](../pattern-collab-surface/SKILL.md) |

Background fill of the local cache (not live updates) is the
[streamed cache sync](../../../docs/architecture/streamed-cache-sync.md).

## Role model

`crates/search/soup/soup_realtime`: a grouped Kafka consumer maps domain events to
recipient-targeted Soup patches, so the client's normalized cache updates
without a refetch. New list or entity updates go through it.

## How we do it

- **Soup patches are the default.** If a field on a Soup entity changes, make
  sure its domain publishes an event and `soup_realtime` maps it; don't add a
  parallel push. Recipients come from current access when the event is
  processed; deletes and membership removals name their recipients explicitly
  ([soup_realtime](../../../crates/search/soup/soup_realtime/AGENTS.md)).
- **Gateway pushes are best effort.** `ConnectionGatewayClient` has a 15 s
  timeout and callers don't wait on delivery; the gateway relays across
  instances through Redis pub/sub and tracks connections in DynamoDB
  ([connection_gateway](../../../services/connection_gateway_service/AGENTS.md)). Use it to
  tell a client to refetch, never as the only copy of data.
- **Subscriptions follow, then query.** A client subscribes before it reads
  the initial state so nothing between the two is lost; the read after
  subscribing uses the primary, not the replica
  ([pattern-graphql](../pattern-graphql/SKILL.md)).
- **Hot paths batch.** No per-message work on websocket paths; accumulate and
  flush on a timer (CS-48). One wedged client must not stall publishers: bound
  every per-connection buffer.

## Gotchas

- A field derived from another domain's data refreshes live only if that
  domain's event reaches `soup_realtime`; this was missed before (GitHub PR
  metadata).
- Duplicate patches happen (redelivery after shutdown); clients apply them
  idempotently.
- The channel audience cache can be ten seconds old; membership events carry
  their recipients for that reason.
- Every websocket frame or relay message carries trace context or records the
  upstream trace id ([observability rule](../../rules/observability.md)).

## Test

`cargo test -p 'soup_realtime_*'` covers event → patch mapping (add a case in
`inbound/src/kafka_consumer/test/`); `cargo test -p connection_gateway` and
`cargo test -p 'agent_session_realtime_*'` cover delivery. End to end, open two
browser sessions on a local stack and watch one update from the other's write,
then find the producer → consumer → subscription trace in Tempo
([`live-debug`](../live-debug/SKILL.md)).
