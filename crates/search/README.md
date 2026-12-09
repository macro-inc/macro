# crates/search

## What it is

Soup and search: Soup (the unified entity listing behind Home and search) with its realtime fan-out and wire models, item filters, name and full-text search, the work feed, activity and the attention feed.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. The Soup filter compilers the on-device
cache runs in the browser and Tauri live in `crates/local_cache`. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`feeds/activity`](feeds/activity/AGENTS.md) | Shared infrastructure behind activity feeds, entity timelines, and attribution sorts across the product (Soup, Documents, Forms, Databases, Initiative, and more): one … |
| [`feeds/activity/core`](feeds/activity/core/AGENTS.md) (package `activity_core`) | Part of `activity`: the domain: models, ports and services. No I/O. |
| [`feeds/activity/inbound`](feeds/activity/inbound/AGENTS.md) (package `activity_inbound`) | Part of `activity`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`feeds/activity/outbound`](feeds/activity/outbound/AGENTS.md) (package `activity_outbound`) | Part of `activity`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`feeds/attention_feed`](feeds/attention_feed/AGENTS.md) | The shared layer under Macro's attention feeds: Home's work feed (`crates/search/feeds/work_feed`) and the notifications inbox (`crates/notifications/notification_inbox`). |
| [`feeds/attention_feed/core`](feeds/attention_feed/core/AGENTS.md) (package `attention_feed_core`) | Part of `attention_feed`: the domain: models, ports and services. No I/O. |
| [`feeds/attention_feed/inbound`](feeds/attention_feed/inbound/AGENTS.md) (package `attention_feed_inbound`) | Part of `attention_feed`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`feeds/attention_feed/outbound`](feeds/attention_feed/outbound/AGENTS.md) (package `attention_feed_outbound`) | Part of `attention_feed`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`feeds/work_feed`](feeds/work_feed/AGENTS.md) | Part of Home — the combined work feed: one paginated, stacked, live-updating list of things that need the viewer's attention plus work they recently did. |
| [`feeds/work_feed/core`](feeds/work_feed/core/AGENTS.md) (package `work_feed_core`) | Part of `work_feed`: the domain: models, ports and services. No I/O. |
| [`item_filters`](item_filters/AGENTS.md) | Belongs to Search (Soup): typed filter DTOs for every entity type searchable in soup/search, plus the AST layer that expands them into a strict, logically-combinable … |
| [`name_search`](name_search/AGENTS.md) | Part of the Search feature. |
| [`search_service`](search_service/AGENTS.md) | Part of the Search feature. |
| [`search_service/core`](search_service/core/AGENTS.md) (package `search_service_core`) | Part of `search_service`: the domain: models, ports and services. No I/O. |
| [`search_service/inbound`](search_service/inbound/AGENTS.md) (package `search_service_inbound`) | Part of `search_service`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`search_service/outbound`](search_service/outbound/AGENTS.md) (package `search_service_outbound`) | Part of `search_service`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`search_types`](search_types/AGENTS.md) | Part of the Search feature. |
| [`soup/soup`](soup/soup/AGENTS.md) | Backs the Home, Recent, Signal/work-feed, and GraphQL Soup query surfaces. |
| [`soup/soup/core`](soup/soup/core/AGENTS.md) (package `soup_core`) | Part of `soup`: the domain: models, ports and services. No I/O. |
| [`soup/soup/inbound`](soup/soup/inbound/AGENTS.md) (package `soup_inbound`) | Part of `soup`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`soup/soup/outbound`](soup/soup/outbound/AGENTS.md) (package `soup_outbound`) | Part of `soup`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`soup/soup_realtime`](soup/soup_realtime/AGENTS.md) | Realtime adapters that keep cached Soup results live for Home, Recent and Signal. |
| [`soup/soup_realtime/core`](soup/soup_realtime/core/AGENTS.md) (package `soup_realtime_core`) | Part of the Soup query feature (Home/Recent/Signal). |
| [`soup/soup_realtime/inbound`](soup/soup_realtime/inbound/AGENTS.md) (package `soup_realtime_inbound`) | Part of the Soup query feature (Home/Recent/Signal): the Kafka consumer that maps document/project/chat/email/channel/property/call/pull-request events to … |
| [`soup/soup_realtime/outbound`](soup/soup_realtime/outbound/AGENTS.md) (package `soup_realtime_outbound`) | Part of the Soup query feature (Home/Recent/Signal): the adapters behind `soup_realtime_core`'s ports. |
| [`soup/soup_types`](soup/soup_types/) | Part of the Soup feed (Home/Recent, the unified activity feed). |
| [`source_items`](source_items/AGENTS.md) | Backfill, audit and tests for the `source_items` listing projection: one row per (source, document/chat/project) that soup reads newest first. |

## Recipes

- Add a crate here: create `crates/search/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.
