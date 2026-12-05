# channel_types

## What it is

Shared types for Channels: `ChannelType` and `ParticipantRole`, the
`comms_channel_type` and `comms_participant_role` Postgres enums. The channels
domain re-exports them (`channels_core::models::{ChannelType,
ParticipantRole}`); they live here so the domain stays free of SQLx while
`comms_db_client` and the channels adapters decode them directly.

## Boundaries

- Depends on: `serde`, `strum`; `utoipa` behind `schema`, `sqlx` behind `sqlx`.
- Used by: `channels_core`, `soup_types` (conversions into its Soup
  copies), and through `channels/sqlx` the channels Postgres adapters and
  `comms_db_client`.

## Checks

- `cargo test -p channel_types --all-features`

## Gotchas

- SQL type names, `rename_all` spellings and variant order are the database
  and wire contract; the doc comments are published OpenAPI descriptions.
- Enable `sqlx` only from adapters.
