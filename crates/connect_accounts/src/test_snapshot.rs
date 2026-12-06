//! Named page snapshots under `snapshots/`, whatever module the test is in.

/// Asserts `page` equals the snapshot called `name`. Update with
/// `INSTA_UPDATE=always cargo nextest run -p connect_accounts`, then read
/// every changed `.snap`.
pub(crate) fn assert_page(name: &str, page: &str) {
    let mut settings = insta::Settings::clone_current();
    settings.set_snapshot_path(concat!(env!("CARGO_MANIFEST_DIR"), "/snapshots"));
    settings.set_prepend_module_to_snapshot(false);
    settings.bind(|| insta::assert_snapshot!(name, page));
}
