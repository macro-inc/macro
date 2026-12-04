# password_import

## What it is

Passwords import: parses 1Password and Bitwarden exports into items the team
vault (`crates/passwords`) accepts. Runs in the browser as wasm, so the raw file
never leaves the device.

## Start here

- `src/draft.rs`: vault limits applied per item; every parser ends here.
- `src/vault.rs`: the vault's limits and login URL rule, public so
  `crates/passwords` validates with the same constants.
- `src/zip_archive.rs`: the only zip reading (`.1pux` `export.data`, Bitwarden
  `data.json`), with bounds and entry-name rules.
- Each parser's `//!` doc names the source format it reads.

## Scope

- Owns: format detection, parsing, mapping to vault kinds and fields, honest
  preview counts, zip-bomb and traversal refusal.
- Not here: writing items, ids, duplicate detection → `crates/passwords`'
  import endpoint; wasm bindings → `password_import_wasm` and the web adapter.

## Boundaries

- Depends on nothing Macro-specific. Pure: no I/O, async, logging or tracing.
- Used by: `password_import_wasm` (enables `reveal-secrets`) and
  `crates/passwords` for `vault` (no features: it never serializes secrets).

## Checks

- `cargo test -p password_import` (golden snapshots via `insta`; explicit rules
  in `src/draft/test.rs` and `tests/import/security.rs`).
- `cargo check -p password_import --target wasm32-unknown-unknown`.
- Fuzz: from `fuzz/`,
  `cargo +nightly fuzz run <target> corpus/<target> ../tests/fixtures`; targets
  `detect`, `one_password_pux`, `one_password_csv`, `bitwarden_json`,
  `bitwarden_csv`, `bitwarden_zip`.

## Gotchas

- Stays wasm-safe: excluded from workspace-hack (`.config/hakari.toml`), zip is
  deflate-only. A native-only dependency breaks the browser build.
- `Debug` on public types prints only kinds, counts and source keys; names, URLs,
  labels and folders are content too (`tests/import/redaction.rs`).
- `Serialize` exists only under `reveal-secrets` and reveals secrets.
- Over-limit values skip the item (`TooLarge`); never truncate. The web copy of
  the limits (`apps/web/src/lib/core/password-import/limits.json`) is checked by
  `password_import_wasm`.
- Bound hostile input by counts, not only bytes: keep new lists behind `Bounded`
  or `Count` (`src/bounded.rs`).
- Only values held in `Secret` are zeroized; parser buffers and serde_json's
  scratch buffer are not.
- 1Password 7 CSV is refused (`UnsupportedVersion`), not read as 1Password 8.
- Source keys must stay unique within one export (1Password uses
  `<account>:<vault>:<item>`, since item uuids repeat across vaults).
- Every loss on an imported item is a `Dropped` part the preview can show; only
  boolean fields turning into text are silent. Bitwarden CSV `name: null` fields
  drop as `EmptyField`.
- Fixtures are synthetic or trimmed from exports of a local vault seeded with
  generated data; never add real exports.

## Format references

Re-check these when an exporter changes.

- 1PUX: <https://support.1password.com/1pux-format/>; 1Password 8 CSV:
  <https://support.1password.com/export/>.
- Bitwarden: <https://bitwarden.com/help/export-your-data/>,
  <https://bitwarden.com/help/condition-bitwarden-import/>.
- Bitwarden's own importers (`bitwarden/clients`,
  `libs/importer/src/importers/`) for format knowledge only; never copy code or
  fixtures.

## Related

- Rules: `.agents/rules/rust/code.md` · Vault writes:
  `crates/passwords/src/domain/models.rs`
