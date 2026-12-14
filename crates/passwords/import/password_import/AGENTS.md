# password_import

Parses 1Password and Bitwarden exports into items the team vault (`crates/passwords`)
accepts. Runs in the browser as wasm (`password_import_wasm`), so the raw file never
leaves the device. Pure: no I/O, async, logging or tracing. Writing items, ids and
duplicate detection → `crates/passwords`' import endpoint, which validates with this
crate's `vault` constants.

## Checks

- `just rust-test -p password_import` (`insta` goldens; explicit rules in
  `src/draft/test.rs` and `tests/import/security.rs`).
- `just rust-check -p password_import --target wasm32-unknown-unknown`.
- Fuzz from `fuzz/`: `cargo +nightly fuzz run <target> corpus/<target> ../tests/fixtures`
  (targets in `fuzz/Cargo.toml`).

## Gotchas

- Stays wasm-safe: excluded from workspace-hack (`.config/hakari.toml`), zip is
  deflate-only; a native-only dependency breaks the browser build.
- `Debug` on public types prints only kinds, counts and source keys; names, URLs,
  labels and folders are content too (`tests/import/redaction.rs`). `Serialize` exists
  only under `reveal-secrets` and reveals secrets; `crates/passwords` enables no features.
- Over-limit values skip the item (`TooLarge`); never truncate. The web copy of the
  limits (`apps/web/src/lib/core/password-import/limits.json`) is checked by
  `password_import_wasm`.
- Bound hostile input by counts, not only bytes: new lists go behind `Bounded` or
  `Count` (`src/bounded.rs`). All zip reading goes through `src/zip_archive.rs`.
- Only values held in `Secret` are zeroized; parser buffers and serde_json's scratch
  buffer are not.
- 1Password 7 CSV is refused (`UnsupportedVersion`), not read as 1Password 8.
- Source keys stay unique within one export (1Password: `<account>:<vault>:<item>`,
  since item uuids repeat across vaults).
- Every loss on an imported item is a `Dropped` part the preview can show; only boolean
  fields turning into text are silent. Bitwarden CSV `name: null` drops as `EmptyField`.
- Fixtures are synthetic or trimmed from a local vault seeded with generated data; never
  add real exports. Bitwarden's own importers are for format knowledge only; never copy
  their code or fixtures.

Formats (re-check when an exporter changes): <https://support.1password.com/1pux-format/>,
<https://support.1password.com/export/>, <https://bitwarden.com/help/export-your-data/>.
