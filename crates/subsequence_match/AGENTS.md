# subsequence_match

## What it is

Pure Unicode normalization and ordered-subsequence matching shared by server
contact search and the client cache; keep matching identical across them.

## Scope

- Owns: normalization, token eligibility, match quality, recipient tiers and
  automated-local-part eligibility, blend arithmetic (`src/ranking.rs`), and
  name-only exact/word-prefix/contains tiers (`src/names.rs`, matching the
  browser's `rankNameMatchesFirst`).
- Not here: authorization, pagination, database reads, each surface's
  weights, or classifying a query as an identity or address (the caller's).
- Used by: `contacts`, `cache-core` (native and WASM).

## Checks

- `cargo test -p subsequence_match`; cache ranking parity:
  `cargo test -p cache-core` (shared TSV fixtures check Rust/browser parity).

## Gotchas

- Keep runtime code dependency-free and WASM-safe; never pull backend
  infrastructure into matching.
- Name suggestions never prove uniqueness.
- Keep automated-mailbox prefix rules independent of the `reply` substring
  fast rejection; preserve every marker and separator form.
- Callers normalize inputs to `subsequence_score`. SQL wildcards are ordinary
  characters here; SQL adapters escape their own patterns.
