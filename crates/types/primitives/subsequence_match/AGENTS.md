# subsequence_match

Pure Unicode normalization and ordered-subsequence matching shared by server
contact search (`contacts`) and the client cache (`cache-core`, native and
wasm). Matching must stay identical across them. Authorization, pagination,
database reads, per-surface weights and classifying a query belong to the
caller.

## Gotchas

- Keep runtime code dependency-free and wasm-safe; never pull backend
  infrastructure into matching.
- Name-only tiers (`src/names.rs`) match the browser's
  `rankNameMatchesFirst`; name suggestions never prove uniqueness.
- Keep automated-mailbox prefix rules independent of the `reply` substring
  fast rejection; preserve every marker and separator form.
- `is_automated_recipient` holds subdomain labels to the local-part rule and
  never the last two labels; the web's `isAutomatedAddress` must agree, through
  `automated-recipient-fixtures.tsv`.
- Callers normalize inputs to `subsequence_score`. SQL wildcards are ordinary
  characters here; SQL adapters escape their own patterns.

## Checks

- Cache ranking parity: `just rust-test -p cache-core` (shared TSV fixtures check
  Rust and browser parity).
