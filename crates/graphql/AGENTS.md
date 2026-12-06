# crates/graphql

GraphQL adapters over the domain crates, and `complete_graph`, which composes them into the schema the document storage service serves. Each `graphql_<area>` crate exposes one domain's types, queries and mutations.

Layer: `graphql` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`complete_graph`](complete_graph/AGENTS.md), [`graphql_activity`](graphql_activity/AGENTS.md), [`graphql_ai_usage`](graphql_ai_usage/AGENTS.md), [`graphql_calendar`](graphql_calendar/), [`graphql_team_agent_mail`](graphql_team_agent_mail/AGENTS.md), [`graphql_time_tracking`](graphql_time_tracking/AGENTS.md), [`graphql_common`](graphql_common/AGENTS.md), [`graphql_contacts`](graphql_contacts/AGENTS.md), [`graphql_crm`](graphql_crm/), [`graphql_email`](graphql_email/AGENTS.md), [`graphql_favorite`](graphql_favorite/), [`graphql_initiative`](graphql_initiative/), [`graphql_notification`](graphql_notification/AGENTS.md), [`graphql_notification_inbox`](graphql_notification_inbox/AGENTS.md), [`graphql_passwords`](graphql_passwords/AGENTS.md), [`graphql_properties`](graphql_properties/AGENTS.md), [`graphql_registered_work`](graphql_registered_work/AGENTS.md), [`graphql_scheduled_action`](graphql_scheduled_action/), [`graphql_soup`](graphql_soup/AGENTS.md), [`graphql_work_feed`](graphql_work_feed/), [`soup_sync_stream`](soup_sync_stream/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).
