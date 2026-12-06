//! One suite per outbound port. Each is generic over the port, so the
//! in-memory adapters here and the production adapters in
//! `connector_outbound` run the same checks. A suite expects a fresh, empty
//! adapter, runs every case, and panics naming the case that failed.

mod clients;
mod clock;
mod connections;
mod ids;
mod lock;
mod recorders;
mod secrets;
mod sessions;
pub(crate) mod support;
mod tokens;
mod transport;
mod vault;

pub use clients::*;
pub use clock::*;
pub use connections::*;
pub use ids::*;
pub use lock::*;
pub use recorders::*;
pub use secrets::*;
pub use sessions::*;
pub use tokens::*;
pub use transport::*;
pub use vault::*;
