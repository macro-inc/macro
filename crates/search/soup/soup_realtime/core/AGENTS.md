# soup_realtime_core

Part of the Soup query feature (Home/Recent/Signal). Keeps cached Soup results live: the domain service expands current access for a changed entity and publishes one `Patch` per recipient to `macro.soup`, and `SoupRealtimeConsumerService` fans recipient-targeted patches out to instance-local, user-keyed subscriptions. No composition root; starts no tasks itself. The Kafka event consumer is `crates/search/soup/soup_realtime/inbound`; the Kafka, access and agent-session adapters are `crates/search/soup/soup_realtime/outbound`. Family guide: [`soup_realtime`](../AGENTS.md).

## Map

- `models`: Versioned output message models.
- `ports`: Inbound and outbound domain ports.
- `service`: Realtime Soup fan-out service.

## Start here

- `src/service.rs`: resolves the current accessors of a batch of patches in
  one access lookup plus an uncached accessor read per entity a removal names
  former accessors of, keeps those who can see an entity again out of its
  former accessors' patch, publishes one `Patch` per recipient to
  `macro.soup`, and runs the subscription fan-out.
- `src/models.rs` + `src/ports.rs`: the `Patch<Entity>` shape and the ports
  the service depends on.

## Scope

- Owns: patch models, ports and fan-out orchestration.
- Not here: mapping source events to patches → `soup_realtime_inbound`;
  Kafka and access adapters → `soup_realtime_outbound`; the Soup query/filter
  logic itself → `soup`; deciding what's filterable/cacheable per entity →
  `soup_filter_projection`.

## Boundaries

  `entity_kind`. Ports and the service are behind the default `ports`
  feature.
  `attention_feed`, the two adapter crates, and the DSS and harness roots.

## Checks

- `just rust-test -p soup_realtime_core`

## Gotchas

- The Soup-topic receiver (`SoupRealtimeConsumerService::run`) returns after
  five failed receives for its supervisor to restart.

## Related

- `README.md`: the patch protocol for non-agent readers.
