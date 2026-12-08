# crates/types

## What it is

Leaf value types shared across the backend and the web client: ids (`macro_user_id`, `bot_id`, `harness_id`), tokens, entity kinds, owners and error responses, and the `shared_types`/`<area>_types` wire models. No I/O; `sqlx`, `utoipa` and similar derives sit behind optional features. New ids get their own `ids/<thing>_id` crate.

Layer: `types` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`ids/agent_session_id`](ids/agent_session_id/AGENTS.md) | Part of agent sessions: `AgentSessionId`, the identity of an agent session, and `ReplicaId`/`ManagerFence`, the harness replica that manages a live session and the … |
| [`ids/bot_id`](ids/bot_id/AGENTS.md) |  |
| [`ids/calendar_event_id`](ids/calendar_event_id/AGENTS.md) | Shared type for Calendar: `CalendarEventId`, the id of a calendar event row Macro stores, a `uuid_id!` newtype (CS-10). |
| [`ids/channel_id`](ids/channel_id/AGENTS.md) | Shared type for Channels: `ChannelId`, the id of a Macro channel, a transparent `Uuid` newtype (CS-10). |
| [`ids/chat_id`](ids/chat_id/AGENTS.md) | Shared type for AI chat: `ChatId`, the `TEXT` id of a chat, as a `nutype` String newtype (CS-10). |
| [`ids/computer_id`](ids/computer_id/) | Shared computer UUID identity, independent of the runtime and harness domains. |
| [`ids/database_id`](ids/database_id/AGENTS.md) | Shared types for Databases: the ids of a database and its parts (`DatabaseId`, `TableId`, `ColumnId`, `RowId`, `OptionId`, `ViewId`, `QueryId`, `PropertyId`), each a … |
| [`ids/document_id`](ids/document_id/AGENTS.md) | Shared type for documents: `DocumentId`, a validated document id. |
| [`ids/email_thread_id`](ids/email_thread_id/AGENTS.md) | Shared type for Email: `EmailThreadId`, the id of an email thread row Macro stores, a `uuid_id!` newtype (CS-10). |
| [`ids/form_id`](ids/form_id/AGENTS.md) | Shared types for Forms: the ids of a form and its parts (`FormId`, `FormSectionId`, `FormQuestionId`, `FormResponseId`, `BookingProfileId`, `BookingEventTypeId`), each a … |
| [`ids/harness_id`](ids/harness_id/AGENTS.md) |  |
| [`ids/id_newtype`](ids/id_newtype/AGENTS.md) | Shared infrastructure: `uuid_id!`, the one way to declare a UUID-backed id newtype (CS-10). |
| [`ids/macro_user_id`](ids/macro_user_id/AGENTS.md) | Shared infrastructure: the identity type used across the whole backend. |
| [`ids/macro_uuid`](ids/macro_uuid/AGENTS.md) |  |
| [`ids/message_id`](ids/message_id/AGENTS.md) | Shared type for messaging: `MessageId`, the id of a message in a channel, document discussion or other message parent, a `uuid_id!` newtype (CS-10) that serializes as … |
| [`ids/pairing_id`](ids/pairing_id/) | Shared pairing UUID identity, independent of the runtime and harness domains. |
| [`ids/project_id`](ids/project_id/AGENTS.md) | Shared type for the Projects feature (folders): `ProjectId`, the `TEXT` id of a project, as a `nutype` String newtype (CS-10). |
| [`ids/team_id`](ids/team_id/AGENTS.md) | Shared type for teams and accounts: `TeamId`, the id of a Macro team, a `uuid_id!` newtype (CS-10) that serializes as the UUID string. |
| [`models/agent_attribution`](models/agent_attribution/AGENTS.md) | The task-local attribution of the current work: the code-mode invocation (agent session) and routine run that caused it, the session's scope and the SDK display verb. |
| [`models/agent_wake`](models/agent_wake/AGENTS.md) | An agent teammate's wake id: one run of its brain, shared by the vault and teammate billing. |
| [`models/ai_tool_annotations`](models/ai_tool_annotations/AGENTS.md) | Pure tool annotation declarations shared by domain tools and the toolset framework. |
| [`models/bulk_upload_types`](models/bulk_upload_types/AGENTS.md) |  |
| [`models/channel_sender`](models/channel_sender/AGENTS.md) |  |
| [`models/channel_types`](models/channel_types/AGENTS.md) | Shared channel kind and participant role enums, with optional schema and SQLx derives. |
| [`models/chat_message`](models/chat_message/AGENTS.md) | Part of AI: the role (`Role`) and content (`ChatMessageContent`, `AssistantMessagePart`) of a stored AI chat message, shared by the agent loop, the chat domain, and the … |
| [`models/computer_types`](models/computer_types/) | Macro computers: values shared by the control plane (`hosted_runtimes`) and the Firecracker host agent's contract (`firecracker_host_api`): `EnrollmentGeneration` … |
| [`models/connection_gateway_models`](models/connection_gateway_models/AGENTS.md) |  |
| [`models/databases_types`](models/databases_types/AGENTS.md) | Part of Macro Databases. |
| [`models/dcs_types`](models/dcs_types/AGENTS.md) |  |
| [`models/document_permission_types`](models/document_permission_types/AGENTS.md) | Shared document permission claims and their existing wire/schema contract. |
| [`models/document_sub_type`](models/document_sub_type/AGENTS.md) |  |
| [`models/email_types`](models/email_types/AGENTS.md) | Part of the Email feature. |
| [`models/entity_access_management_types`](models/entity_access_management_types/AGENTS.md) |  |
| [`models/entity_basic_types`](models/entity_basic_types/AGENTS.md) | Shared types: the `DocumentBasic`, `ChatBasic` and `BasicProject` rows that db queries load and `entity_access`'s axum extractors read from request extensions. |
| [`models/entity_kind`](models/entity_kind/AGENTS.md) | Shared entity identity and presentation vocabulary, without persistence or authorization policy. |
| [`models/forms_types`](models/forms_types/) | Part of Macro Forms. |
| [`models/macro_sync_service_jwt`](models/macro_sync_service_jwt/AGENTS.md) |  |
| [`models/message_parent`](models/message_parent/AGENTS.md) |  |
| [`models/model_file_type`](models/model_file_type/AGENTS.md) |  |
| [`models/model_owner`](models/model_owner/AGENTS.md) | Shared infrastructure used by nearly every domain crate with typed ownership. |
| [`models/model_user`](models/model_user/AGENTS.md) |  |
| [`models/notification_state`](models/notification_state/AGENTS.md) | Part of the notifications feature. |
| [`models/opensearch_types`](models/opensearch_types/AGENTS.md) |  |
| [`models/permissions_types`](models/permissions_types/AGENTS.md) | Part of entity sharing/permissions, used across nearly every feature. |
| [`models/properties_types`](models/properties_types/) | Part of the custom-properties feature (custom fields on documents, CRM records, and other entities). |
| [`models/sfs_types`](models/sfs_types/AGENTS.md) |  |
| [`models/shared_types`](models/shared_types/) | Shared infrastructure underlying Documents, chat, and authentication. |
| [`models/soup_property`](models/soup_property/AGENTS.md) | Soup and search: `SoupProperty`, the property (definition plus value) attached to a Soup item or search row. |
| [`models/stripe_provider`](models/stripe_provider/AGENTS.md) | Billing: the `StripeTypes` trait a domain core names Stripe ids and subscription status through, without the Stripe SDK. |
| [`models/team_types`](models/team_types/AGENTS.md) |  |
| [`models/trigger_context`](models/trigger_context/AGENTS.md) | Part of agent sessions: plain data for why an agent was called, shared by whatever calls an agent, the runtimes that serve it, and the service that composes its prompt. |
| [`models/user_quota`](models/user_quota/AGENTS.md) |  |
| [`primitives/bearer_token`](primitives/bearer_token/AGENTS.md) | Shared infrastructure for agent sessions and auth: the SHA-256 digest and display prefix of the bearer tokens Macro mints for bots (`mbot_…`) and harnesses (`mhns_…`). |
| [`primitives/cowlike`](primitives/cowlike/AGENTS.md) |  |
| [`primitives/filter_ast`](primitives/filter_ast/AGENTS.md) |  |
| [`primitives/grouping_types`](primitives/grouping_types/AGENTS.md) |  |
| [`primitives/maybe_send`](primitives/maybe_send/AGENTS.md) |  |
| [`primitives/model_error_response`](primitives/model_error_response/AGENTS.md) |  |
| [`primitives/natural_time`](primitives/natural_time/AGENTS.md) | Reads English date and time phrases ("next friday at 3", "end of month", "nov 5-7", "in 2 hours") into calendar dates for task due dates, reminders and calendar events … |
| [`primitives/non_empty`](primitives/non_empty/AGENTS.md) |  |
| [`primitives/pagination_types`](primitives/pagination_types/) | Shared infrastructure. |
| [`primitives/phone_number`](primitives/phone_number/AGENTS.md) | International phone normalization and readable formatting; no country guessing or extensions. |
| [`primitives/s3_key`](primitives/s3_key/AGENTS.md) | Part of shared infrastructure (cloud storage). |
| [`primitives/search_cursor_types`](primitives/search_cursor_types/AGENTS.md) |  |
| [`primitives/subsequence_match`](primitives/subsequence_match/AGENTS.md) | Pure Unicode normalization and ordered-subsequence matching shared by server contact search and the client cache. |

## Recipes

- Add a crate here: create `crates/types/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.
