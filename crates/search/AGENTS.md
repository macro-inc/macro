# crates/search

Soup and search: Soup (the unified entity listing behind Home and search) with its realtime fan-out and wire models, item filters, name and full-text search, the work feed, activity and the attention feed.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. The Soup filter compilers the on-device
cache runs in the browser and Tauri live in `crates/local_cache`. `cargo x deps` reports edges that break it.

Crates: [`feeds/activity`](feeds/activity/AGENTS.md), [`feeds/attention_feed`](feeds/attention_feed/AGENTS.md), [`feeds/work_feed`](feeds/work_feed/AGENTS.md), [`item_filters`](item_filters/AGENTS.md), [`name_search`](name_search/AGENTS.md), [`search_service`](search_service/AGENTS.md), [`search_types`](search_types/AGENTS.md), [`soup/soup`](soup/soup/AGENTS.md), [`soup/soup_realtime`](soup/soup_realtime/AGENTS.md), [`soup/soup_types`](soup/soup_types/), [`source_items`](source_items/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).
