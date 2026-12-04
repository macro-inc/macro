# secret_masking

## What it is

The one masker for secrets in text, for the whole repository: a table of
secret shapes (`shapes.json`: Slack, GitHub, AWS, OpenAI, Anthropic, Google
keys, JWTs, bearer/basic credentials, credential headers, secret fields, URL
passwords, private keys, ...), a scan for long random-looking strings, and
masking of secrets known by value.

## How it works

`Masker::mask` runs three passes: known values (`…[redacted NAME]`), known
shapes (hint kept, `xoxb-…[redacted 44 chars]`), then random-looking runs
(`…[redacted 24 chars]`). `Masker::mask_known` runs only the first, for
text whose structure must survive (serialized JSON parsed again). Each scan is linear and anchored at the places a
token may start, so masking is idempotent and costs one pass per kind.

## Start here

- `shapes.json`: the table. `src/table.rs`: its typed form (`SecretKind`).
- `src/shapes.rs`, `src/random.rs`: the two scans; the TypeScript copy in
  `packages/teammate/behavior/redaction/index.ts` walks the same way.
- `fixtures.json`: the shared corpus, run by `src/test.rs` and by the
  teammate's `redaction.test.ts`.

## Boundaries

- Depends on: `regex`, `serde_json`. No IO.
- Used by: `packages/teammate` (copy of `shapes.json`, held equal by its
  tests), `agent_session` (MCP header values in stored frames),
  `code_execution` (the run's token in its output),
  `crates/agents/agent_fold/scripts/sanitize_recording.py` through
  `find_shapes` (the `secret_shapes` binary).

## Recipes

- Add a shape: a `SecretKind` variant, its row in `shapes.json`, cases in
  `fixtures.json`, then copy `shapes.json` to
  `packages/teammate/behavior/redaction/shapes.json`. Write regexes both
  Rust and JavaScript (`u` flag) read alike: no look-around (use `holds`,
  `followedBy`, `startsInWord`), and `[ \t\n\r\f\v]`, never `\s`, whose
  Unicode sets differ.

## Checks

- `cargo test -p secret_masking`
- `bun test behavior/redaction` in `packages/teammate` (same corpus).

## Gotchas

- Fixture secrets are split into parts (`"text": ["xox", "b-…"]`) so no
  secret scanner sees a whole one in the repository.
- Mask lengths count UTF-16 units, as the TypeScript copy does.
- A pattern shape is matched in a `longestMatch` window, so a scan stays
  linear however often a `holds` check fails; a secret that fills the window
  and holds is then matched to its end.

## Known exceptions

These mask on their own, on purpose; don't add a second secret table to them.

- `apps/web/tauri/src-tauri/src/crash_reports/scrub.rs`: a PII word
  tokenizer in the desktop app's own Cargo workspace, which takes no path
  dependency on `crates/`.
- `infra/k8s/observability/cluster/modules/derived-metrics/errors.nix`: OTTL
  rules that run in the collector, outside Rust and TypeScript.
- URL and field stripping (`macro_tower_layers` path params,
  `genai_telemetry` `redact_uri`, sign-in URL logging, `telemetryUrl.ts`,
  webhook stored headers, WAF field lists): structure by name, not shape.

## Related

- Rules: `.agents/rules/secret-masking.md`
