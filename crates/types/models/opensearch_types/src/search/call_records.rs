//! Call record search arguments.

/// Which fields a call search matches on. `Content` (the default) preserves
/// the segment-only `has_child` behavior. `Name` matches the parent `name`.
/// `NameContent` matches either. Mirrors `DocumentSearchMode`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CallRecordSearchMode {
    /// Match terms against the parent `name` only.
    Name,
    /// Match terms against segment `content` only.
    #[default]
    Content,
    /// Match terms against either the parent `name` or segment `content`.
    NameContent,
}
