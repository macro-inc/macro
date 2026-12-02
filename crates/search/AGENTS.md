# crates/search

## What it is

Soup and search: Soup (the unified entity listing behind Home and search) with its realtime fan-out and wire models, item filters and their local-cache compilers, name and full-text search, the work feed, activity and the attention feed.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on; `item_filter_index`, `soup_filter_projection`
and `soup_filter_cache_adapter` are in the `client` layer, because the on-device
cache runs them in the browser and Tauri. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`activity`](activity/AGENTS.md) | Shared infrastructure behind activity feeds, entity timelines, and attribution sorts across the product (Soup, Documents, Forms, Databases, Initiative, and more): one … |
| [`activity/core`](activity/core/AGENTS.md) (package `activity_core`) | Part of `activity`: the domain: models, ports and services. No I/O. |
| [`activity/inbound`](activity/inbound/AGENTS.md) (package `activity_inbound`) | Part of `activity`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`activity/outbound`](activity/outbound/AGENTS.md) (package `activity_outbound`) | Part of `activity`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`attention_feed`](attention_feed/AGENTS.md) | The shared layer under Macro's attention feeds: Home's work feed (`crates/search/work_feed`) and the notifications inbox (`crates/notifications/notification_inbox`). |
| [`attention_feed/core`](attention_feed/core/AGENTS.md) (package `attention_feed_core`) | Part of `attention_feed`: the domain: models, ports and services. No I/O. |
| [`attention_feed/inbound`](attention_feed/inbound/AGENTS.md) (package `attention_feed_inbound`) | Part of `attention_feed`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`attention_feed/outbound`](attention_feed/outbound/AGENTS.md) (package `attention_feed_outbound`) | Part of `attention_feed`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`item_filter_index`](item_filter_index/AGENTS.md) | Compiles `EntityFilterAst` filter trees into the `predicate_index` IR that decides flat Soup eligibility (package `item-filter-index`). Wasm-safe. |
| [`item_filters`](item_filters/AGENTS.md) | Belongs to Search (Soup): typed filter DTOs for every entity type searchable in soup/search, plus the AST layer that expands them into a strict, logically-combinable … |
| [`name_search`](name_search/AGENTS.md) | Part of the Search feature. |
| [`search_service`](search_service/AGENTS.md) | Part of the Search feature. |
| [`search_service/core`](search_service/core/AGENTS.md) (package `search_service_core`) | Part of `search_service`: the domain: models, ports and services. No I/O. |
| [`search_service/inbound`](search_service/inbound/AGENTS.md) (package `search_service_inbound`) | Part of `search_service`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`search_service/outbound`](search_service/outbound/AGENTS.md) (package `search_service_outbound`) | Part of `search_service`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`search_types`](search_types/AGENTS.md) | Part of the Search feature. |
| [`soup`](soup/AGENTS.md) | Backs the Home, Recent, Signal/work-feed, and GraphQL Soup query surfaces. |
| [`soup/core`](soup/core/AGENTS.md) (package `soup_core`) | Part of `soup`: the domain: models, ports and services. No I/O. |
| [`soup/inbound`](soup/inbound/AGENTS.md) (package `soup_inbound`) | Part of `soup`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`soup/outbound`](soup/outbound/AGENTS.md) (package `soup_outbound`) | Part of `soup`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`soup_filter_cache_adapter`](soup_filter_cache_adapter/AGENTS.md) | The Soup host adapter for the on-device cache: compiles GraphQL Soup-filter queries to the cache's query and projection IR (package `soup-filter-cache-adapter`). |
| [`soup_filter_projection`](soup_filter_projection/AGENTS.md) | Soup projection helpers and the versioned wire format for an entity's filterable facts, shared by server and client cache (package `soup-filter-projection`). |
| [`soup_realtime`](soup_realtime/AGENTS.md) | Part of the Soup query feature (Home/Recent/Signal): a facade over the split realtime Soup crates, which keep cached Soup results live. |
| [`soup_realtime/core`](soup_realtime/core/AGENTS.md) (package `soup_realtime_core`) | Part of the Soup query feature (Home/Recent/Signal). |
| [`soup_realtime/inbound`](soup_realtime/inbound/AGENTS.md) (package `soup_realtime_inbound`) | Part of the Soup query feature (Home/Recent/Signal): the Kafka consumer that maps document/project/chat/email/channel/property/call/pull-request events to … |
| [`soup_realtime/outbound`](soup_realtime/outbound/AGENTS.md) (package `soup_realtime_outbound`) | Part of the Soup query feature (Home/Recent/Signal): the adapters behind `soup_realtime_core`'s ports. |
| [`soup_types`](soup_types/AGENTS.md) | Part of the Soup feed (Home/Recent, the unified activity feed). |
| [`source_items`](source_items/AGENTS.md) | Backfill, audit and tests for the `source_items` listing projection: one row per (source, document/chat/project) that soup reads newest first. |
| [`work_feed`](work_feed/AGENTS.md) | Part of Home — the combined work feed: one paginated, stacked, live-updating list of things that need the viewer's attention plus work they recently did. |
| [`work_feed/core`](work_feed/core/AGENTS.md) (package `work_feed_core`) | Part of `work_feed`: the domain: models, ports and services. No I/O. |

## Recipes

- Add a crate here: create `crates/search/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.
