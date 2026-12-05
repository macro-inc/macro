//! Part of `saved_views`: the outbound adapters behind the core's ports: storage, queues and external clients.

pub mod merge;

mod pgsql;

pub use pgsql::PgViewStorage;
