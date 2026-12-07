# crates/comms

## What it is

Messaging: channels and their messages, labels and bots, AI chat (`ai_chat`), calls, contacts, the connection gateway port, Slack integration and external chats, WhatsApp linked devices (`whatsapp/`), mention parsing, and their shared store (`comms_db_client`).

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`ai_chat`](ai_chat/AGENTS.md) | Part of AI chat: chats and chat messages, persistence, HTTP/toolset adapters, and lifecycle events. |
| [`ai_chat/core`](ai_chat/core/AGENTS.md) (package `ai_chat_core`) | Part of `ai_chat`: the domain: models, ports and services. No I/O. |
| [`ai_chat/inbound`](ai_chat/inbound/AGENTS.md) (package `ai_chat_inbound`) | Part of `ai_chat`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`ai_chat/outbound`](ai_chat/outbound/AGENTS.md) (package `ai_chat_outbound`) | Part of `ai_chat`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`call`](call/AGENTS.md) | Part of Calls: Macro's video/audio call management (hexagonal), using LiveKit as the RTC backend — call lifecycle, LiveKit rooms, recordings, and in-call chat. |
| [`call/core`](call/core/AGENTS.md) (package `call_core`) | Part of `call`: the domain: models, ports and services. No direct adapter I/O. |
| [`call/inbound`](call/inbound/AGENTS.md) (package `call_inbound`) | Part of `call`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`call/outbound`](call/outbound/AGENTS.md) (package `call_outbound`) | Part of `call`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`channel_bots`](channel_bots/AGENTS.md) | Part of Chat and Documents: built-in agents for document comments and channel messages. |
| [`channel_bots/core`](channel_bots/core/AGENTS.md) (package `channel_bots_core`) | Part of `channel_bots`: the domain: models, ports and services. No I/O. |
| [`channel_bots/inbound`](channel_bots/inbound/AGENTS.md) (package `channel_bots_inbound`) | Part of `channel_bots`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`channel_bots/outbound`](channel_bots/outbound/AGENTS.md) (package `channel_bots_outbound`) | Part of `channel_bots`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`channel_change_db_utils`](channel_change_db_utils/AGENTS.md) | SQL for the channel change counters and their append-only log, appended inside each domain's own write transaction. |
| [`channel_labels`](channel_labels/AGENTS.md) | Part of Chat: shared or private named groups of chat channels shown in the Chat sidebar, following the standard hexagonal crate layout. |
| [`channel_labels/core`](channel_labels/core/AGENTS.md) (package `channel_labels_core`) | Part of `channel_labels`: the domain: models, ports and services. No I/O. |
| [`channel_labels/inbound`](channel_labels/inbound/AGENTS.md) (package `channel_labels_inbound`) | Part of `channel_labels`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`channel_labels/outbound`](channel_labels/outbound/AGENTS.md) (package `channel_labels_outbound`) | Part of `channel_labels`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`channels`](channels/AGENTS.md) | Part of Chat: paginated channel messages — threads, reactions, attachments, DMs, and the shared message store other domains discuss things on. |
| [`channels/core`](channels/core/AGENTS.md) (package `channels_core`) | Part of `channels`: the domain: models, ports and services. No I/O. |
| [`channels/inbound`](channels/inbound/AGENTS.md) (package `channels_inbound`) | Part of `channels`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`channels/outbound`](channels/outbound/AGENTS.md) (package `channels_outbound`) | Part of `channels`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`comms_db_client`](comms_db_client/) | Part of Chat's shared infrastructure: the query layer for channel messages, participants, mentions, and activity — the shared tables behind channel/document … |
| [`connection`](connection/) | Part of shared infrastructure: a domain port over the connection gateway, sending realtime invalidation events and arbitrary channel messages to users, independent of … |
| [`connection/core`](connection/core/) (package `connection_core`) | Part of `connection`: the domain: models, ports and services. No direct adapter I/O. |
| [`connection/outbound`](connection/outbound/) (package `connection_outbound`) | Part of `connection`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`contacts`](contacts/AGENTS.md) | The contacts family's entry point: re-exports `contacts_core`, `contacts_inbound` and `contacts_outbound` as `domain`, `inbound` and `outbound`. |
| [`contacts/core`](contacts/core/AGENTS.md) (package `contacts_core`) | Part of Contacts: the contact graph, meaning who each user knows, built from message and call activity and explicit relationships. |
| [`contacts/inbound`](contacts/inbound/AGENTS.md) (package `contacts_inbound`) | Part of Contacts: the HTTP handlers, router, DTOs and Swagger, and the SQS worker that ingests contact-affecting events (feature `worker`), both driving … |
| [`contacts/outbound`](contacts/outbound/AGENTS.md) (package `contacts_outbound`) | Part of Contacts: the adapters behind `contacts_core`'s ports. |
| [`external_chat`](external_chat/AGENTS.md) | External chats: a chat from another messaging service (WhatsApp is the one provider) added to Macro as an independently shared `ExternalChat` entity. |
| [`external_chat/core`](external_chat/core/AGENTS.md) (package `external_chat_core`) | Part of `external_chat`: the domain: models, ports and services. No I/O. |
| [`external_chat/inbound`](external_chat/inbound/AGENTS.md) (package `external_chat_inbound`) | Part of `external_chat`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`external_chat/outbound`](external_chat/outbound/AGENTS.md) (package `external_chat_outbound`) | Part of `external_chat`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`media_shape`](media_shape/AGENTS.md) |  |
| [`mention_utils`](mention_utils/AGENTS.md) | Shared infrastructure for the `@mention` feature, used by messages, documents, and notifications. |
| [`message_write_gate`](message_write_gate/AGENTS.md) | Process-wide write admission per message parent, taken before a write acquires its database connection. |
| [`messages`](messages/AGENTS.md) | The messaging/discussions feature: anchored discussions on channels and documents. |
| [`messages/core`](messages/core/AGENTS.md) (package `messages_core`) | Part of `messages`: the domain: models, ports and services. No direct adapter I/O. |
| [`messages/inbound`](messages/inbound/AGENTS.md) (package `messages_inbound`) | Part of `messages`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`messages/outbound`](messages/outbound/AGENTS.md) (package `messages_outbound`) | Part of `messages`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`slack_integration`](slack_integration/AGENTS.md) | Part of the channels/chat (messaging) feature — lets a team bring its Slack history into Macro. |
| [`slack_integration/core`](slack_integration/core/AGENTS.md) (package `slack_integration_core`) | Part of `slack_integration`: the domain: models, ports and services. No I/O. |
| [`slack_integration/inbound`](slack_integration/inbound/AGENTS.md) (package `slack_integration_inbound`) | Part of `slack_integration`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`slack_integration/outbound`](slack_integration/outbound/AGENTS.md) (package `slack_integration_outbound`) | Part of `slack_integration`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`whatsapp/whatsapp_linked`](whatsapp/whatsapp_linked/AGENTS.md) | The WhatsApp provider of external chats (`crates/comms/external_chat`): personal WhatsApp accounts linked as devices, owner-bound pairing, the account's chat list and rosters … |
| [`whatsapp/whatsapp_linked/core`](whatsapp/whatsapp_linked/core/AGENTS.md) (package `whatsapp_linked_core`) | Part of `whatsapp_linked`: the domain: models, ports and services. No I/O. |
| [`whatsapp/whatsapp_linked/inbound`](whatsapp/whatsapp_linked/inbound/AGENTS.md) (package `whatsapp_linked_inbound`) | Part of `whatsapp_linked`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`whatsapp/whatsapp_linked/outbound`](whatsapp/whatsapp_linked/outbound/AGENTS.md) (package `whatsapp_linked_outbound`) | Part of `whatsapp_linked`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`whatsapp/whatsapp_store_pg`](whatsapp/whatsapp_store_pg/AGENTS.md) | Part of WhatsApp linked devices: the Postgres implementation of every `whatsmeow::store` trait for one linked account, with per-account envelope encryption (KMS-wrapped … |
| [`whatsapp/whatsmeow`](whatsapp/whatsmeow/AGENTS.md) | A faithful 1:1 Rust port of [whatsmeow](https://github.com/tulir/whatsmeow), the Go client for WhatsApp's web multidevice (linked device) API. |
| [`whatsapp/whatsmeow_proto`](whatsapp/whatsmeow_proto/AGENTS.md) | The protobuf types of the `whatsmeow` port (WhatsApp linked-device client): prost code generated at build time from whatsmeow's `proto/` tree, kept in its own crate so … |
| [`whatsapp/whatsmeow_signal`](whatsapp/whatsmeow_signal/AGENTS.md) | The Signal protocol for WhatsApp linked devices: `Libsignal` implements the whatsmeow port's `signal::{CurveSignatures, SignalProtocol}` traits … |

## Recipes

- Add a crate here: create `crates/comms/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.
