//! The adapters behind the `channels` ports: the Postgres repository, the
//! connection gateway, contacts and notification dispatchers, and the
//! static-file uploads.

#![deny(missing_docs)]

/// Batch channel-name resolution backed by Postgres.
pub mod channel_name;
/// Connection-gateway realtime adapter for channel side effects.
pub mod connection_gateway_realtime;
/// Contacts adapter for channel side effects.
pub mod contacts_dispatcher;
/// Entity-access adapter authorizing comment references by their parent.
pub mod entity_access_comment_parents;
/// Notification adapter for channel notification side effects.
pub mod notification_sender;
/// Postgres adapter for what a bot created for a person's request.
pub mod pg_agent_creations;
/// Postgres adapter for channel reference share-permission side effects.
pub mod pg_channel_reference_share_permissions;
/// Postgres channel reads for search and the search indexer.
pub mod pg_channel_search;
/// Postgres repository for channels.
pub mod pg_channels_repo;
/// Postgres context adapter for channel side-effect policy.
pub mod pg_side_effect_context;
/// Raw channel writers for seed data and tests.
pub mod seed;
/// Static-file adapter that reserves channel media uploads.
pub mod static_file_media_uploads;
/// Static-file metadata adapter for channel pictures.
pub mod static_file_pictures;
