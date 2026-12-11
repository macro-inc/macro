//! Mail deleted for good in Outlook.
//!
//! Exchange doesn't delete such mail at once: emptying Deleted Items or Junk
//! by hand or by retention, or Shift+Delete, moves it to a folder under
//! Recoverable Items, where Graph still reads it by id until its retention
//! ends. No folder listing shows those folders, so discovery reads them apart
//! and keeps their ids beside the catalog, and a message read in one is
//! settled as gone. Mail in any other folder the catalog lacks (one made since
//! the last discovery, or a hidden one) is read as it always was.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Turns the Recoverable Items read and the settling it allows on. The host
/// sets it from its feature flag; off, discovery and message reads work as
/// they did before it.
#[derive(Debug, Clone, Default)]
pub struct RecoverableItems(Arc<AtomicBool>);

impl RecoverableItems {
    pub fn enabled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// Returns whether it was on before.
    pub fn set(&self, enabled: bool) -> bool {
        self.0.swap(enabled, Ordering::Relaxed)
    }
}
