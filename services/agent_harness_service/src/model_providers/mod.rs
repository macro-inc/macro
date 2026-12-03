//! Concrete outbound adapters for fresh model discovery.

mod access;
mod cursor;
mod in_memory;
mod known;
mod macrod;

pub use access::VisibleHarnessAccess;
pub use cursor::CursorModels;
pub use in_memory::InMemoryModels;
pub use known::PgKnownModels;
pub(crate) use macrod::ModelProbeEvent;
pub use macrod::{MACROD_MODEL_PROBE_TIMEOUT, MacrodModels};
