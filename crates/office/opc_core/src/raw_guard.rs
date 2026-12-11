//! Raw-bytes passthrough guard for lossless XML round-tripping.

use serde::{Deserialize, Serialize};

use crate::types::{Sha256Hex, XmlFragment};

/// Guards an original XML fragment with the SHA-256 hash of its canonical model bytes.
///
/// On export, if the current canonical model bytes hash to [`Self::canonical_hash`],
/// the original [`XmlFragment`] is emitted verbatim without re-serialization; only
/// when the model changed is the serializer invoked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawGuard {
    raw: XmlFragment,
    canonical_hash: Sha256Hex,
}

impl RawGuard {
    /// Captures `raw` alongside the SHA-256 digest of `canonical_bytes`.
    pub fn new(raw: XmlFragment, canonical_bytes: &[u8]) -> Self {
        Self {
            raw,
            canonical_hash: Sha256Hex::digest(canonical_bytes),
        }
    }

    /// Reconstructs a `RawGuard` from a previously stored fragment and digest.
    pub fn from_parts(raw: XmlFragment, canonical_hash: Sha256Hex) -> Self {
        Self {
            raw,
            canonical_hash,
        }
    }

    /// The original captured XML fragment.
    pub fn raw(&self) -> &XmlFragment {
        &self.raw
    }

    /// The canonical model digest recorded at capture time.
    pub fn canonical_hash(&self) -> &Sha256Hex {
        &self.canonical_hash
    }

    /// Returns `true` when `current_canonical_bytes` differ from the guarded snapshot.
    pub fn is_dirty(&self, current_canonical_bytes: &[u8]) -> bool {
        Sha256Hex::digest(current_canonical_bytes) != self.canonical_hash
    }

    /// Returns the original [`XmlFragment`] verbatim if unmodified, otherwise runs `serialize`.
    pub fn emit(
        &self,
        current_canonical_bytes: &[u8],
        serialize: impl FnOnce() -> XmlFragment,
    ) -> XmlFragment {
        if self.is_dirty(current_canonical_bytes) {
            serialize()
        } else {
            self.raw.clone()
        }
    }

    /// Fallible variant of [`RawGuard::emit`].
    pub fn try_emit<E>(
        &self,
        current_canonical_bytes: &[u8],
        serialize: impl FnOnce() -> Result<XmlFragment, E>,
    ) -> Result<XmlFragment, E> {
        if self.is_dirty(current_canonical_bytes) {
            serialize()
        } else {
            Ok(self.raw.clone())
        }
    }
}

#[cfg(test)]
mod test;
