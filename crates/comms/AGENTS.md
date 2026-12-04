# crates/comms

Messaging: channels and their messages, labels and bots, AI chat (`ai_chat`), calls, contacts, the connection gateway port, Slack integration and external chats, mention parsing, and their shared store (`comms_db_client`).

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`ai_chat`](ai_chat/AGENTS.md), [`call`](call/AGENTS.md), [`channel_bots`](channel_bots/AGENTS.md), [`channel_labels`](channel_labels/AGENTS.md), [`channels`](channels/AGENTS.md), [`comms_db_client`](comms_db_client/), [`connection`](connection/), [`contacts`](contacts/AGENTS.md), [`external_chat`](external_chat/AGENTS.md), [`mention_utils`](mention_utils/AGENTS.md), [`messages`](messages/AGENTS.md), [`slack_integration`](slack_integration/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).
