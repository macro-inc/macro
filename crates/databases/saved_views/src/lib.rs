//! The `saved_views` family: re-exports its layer as `domain`. Depend on a
//! layer crate directly when you need only one:
//! - `saved_views_core`: the domain: models, ports and services. No I/O.
//! - `saved_views_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`saved_views_core`).
pub use saved_views_core as domain;

pub use saved_views_core::{ExcludedDefaultView, ExcludedDefaultViewStorage, View, ViewPatch};
pub use saved_views_outbound::{PgViewStorage, merge};
