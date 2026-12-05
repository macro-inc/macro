# soup_filter_projection

Direct-field Soup projection helpers and the versioned wire format for caching
an authoritative Soup entity's filterable facts, shared by server and client
cache code. Filter compilation and optimistic patches belong to
`soup_filter_cache_adapter`.

## Gotchas

- Keep legacy multi-status capsules decodable, but emit no task Status membership from nonsingleton input; check cardinality before deduplication and validate at most one legacy Status fact.

- Decoding stays backward-compatible with every
  `SOUP_CACHE_PROJECTION_WIRE_VERSION_V*` still in the wild: never remove an
  old decode branch. A wire bump is a new `SoupCacheProjectionCapsuleVN` and
  version const, then the new default.
- `default-features = false` (no `models`) is the wasm-safe build; never add a
  non-optional dependency on `soup` or `models_soup` outside `models`.
- Mail capsules target `soup-mail-v5` (spam/trash-free All Mail previews);
  property-backed Mail projections use `soup-mail-v6`. Legacy `soup-mail-v2`
  capsules still decode but cannot establish current Mail completeness.
- Use `mail_legacy_v2` at the server transport boundary for clients without an
  explicit `soup-mail-v5` capability, including unsupported advertised
  profiles; keep the frozen v2 golden wire payload compatible with deployed
  native engines.

## Checks

- `cargo test -p soup-filter-projection --no-default-features` for the
  wasm-facing build.
