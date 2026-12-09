//! mj's own messages: warnings and errors on stderr, one `mj: ` line each. stdout
//! belongs to the command mj runs, so nothing of mj's ever goes there.

use tracing::Level;

/// Installs the subscriber. It starts no thread, so settings may still fork
/// after it.
pub fn init() {
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_max_level(Level::WARN)
        .without_time()
        .with_level(false)
        .with_target(false)
        .try_init();
}
