//! Validated ECMA-376 OPC value types and deterministic id allocation.
//!
//! All newtypes validate their invariants at construction time and during
//! serde deserialization. Only format-agnostic, package-level OPC constants
//! live here.

mod asset_types;
mod media;
mod part_path;

pub use asset_types::{AssetDescriptor, BlobRef, Sha256Hex, XmlFragment};
pub use media::{ContentType, IdSource, RelId, RelType};
pub use part_path::{PartPath, RelSource, percent_decode};

#[cfg(test)]
mod test;
