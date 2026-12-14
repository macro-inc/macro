# secret_masking

The repository's one masker for secrets in text: a table of secret shapes
(`shapes.json`), a scan for long random-looking strings, and masking of
secrets known by value. `Masker::mask` runs known values, then shapes, then
random runs; `Masker::mask_known` runs only the first, for text whose
structure must survive (JSON parsed again).

## Gotchas

- `packages/teammate/behavior/redaction/` is a TypeScript copy that walks the
  same way, with a copy of `shapes.json` its tests hold equal; a new shape is
  a `SecretKind` variant, a `shapes.json` row, `fixtures.json` cases, then the
  copy.
- Write regexes both Rust and JavaScript (`u` flag) read alike: no
  look-around (use `holds`, `followedBy`, `startsInWord`), and
  `[ \t\n\r\f\v]`, never `\s`, whose Unicode sets differ.
- Scans are linear and anchored where a token may start, so masking is
  idempotent. A pattern shape matches in a `longestMatch` window so a failing
  `holds` check stays linear; a secret that fills the window and holds is
  matched to its end.
- The first pass masks what a second would find (`masking_twice_*` tests): a
  masked shape's kept hint is scanned as the masked text is, and a path's
  pieces before a masked one are judged as one run. Not yet: hex that a
  shorter mask brings within a label's reach, and a token right after a
  `data:` URL the two passes skip from different places.
- Mask lengths count UTF-16 units, as the TypeScript copy does.
- Fixture secrets are split into parts (`"text": ["xox", "b-…"]`) so no secret
  scanner sees a whole one in the repository.
- Known exceptions mask on their own on purpose; never add a second secret
  table to them: the desktop crash-report scrubber
  (`apps/web/tauri/src-tauri/src/crash_reports/scrub.rs`, its own Cargo
  workspace), the collector's OTTL rules
  (`infra/k8s/observability/cluster/modules/derived-metrics/errors.nix`), and
  URL and field stripping by name (path params, `redact_uri`,
  `telemetryUrl.ts`, webhook stored headers, WAF field lists).

## Checks

- `just rust-test -p secret_masking` and `bun test behavior/redaction` in
  `packages/teammate` (the same `fixtures.json` corpus).
