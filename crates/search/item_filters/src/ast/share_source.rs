#[cfg(test)]
mod test;

use serde::{Deserialize, Serialize};

/// Viewer-relative share provenance filter for shared items.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ShareSource {
    /// Shared directly with the requesting viewer (direct person share, `@mention`, or DM).
    Direct,
    /// Shared via a team or non-DM channel, and not also shared directly.
    TeamOrChannel,
}
