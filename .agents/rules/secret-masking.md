---
description: "Secrets in text are masked only through crates/platform/auth/secret_masking and its table."
paths:
  - "crates/**/*.rs"
  - "services/**/*.rs"
  - "apps/web/tauri/**/*.rs"
  - "packages/teammate/**/*.ts"
  - "crates/**/*.py"
  - "tooling/**"
globs: "crates/**/*.rs,services/**/*.rs,apps/web/tauri/**/*.rs,packages/teammate/**/*.ts,crates/**/*.py,tooling/**"
alwaysApply: false
---

# Mask secrets only through secret_masking

Hand-written lists of token shapes drift apart: one masks a Slack or GitHub
token another lets through. There is one table (`crates/platform/auth/secret_masking/shapes.json`)
and one algorithm.

- **CS-74** Mask secrets in text (logs, spans, transcripts, tool output, error
  messages) with `secret_masking::mask` / `Masker` in Rust, and
  `maskSecrets` / `maskSecretsIn` from `packages/teammate/behavior/redaction`
  in the teammate. Secrets known by value go in as known secrets
  (`KnownSecret`, `known`), never a `replace` of your own.
- Never add a token regex or a `[REDACTED]` replacement elsewhere. A new
  shape is a row in `shapes.json`, a case in `fixtures.json`, and the copy in
  `packages/teammate/behavior/redaction/shapes.json`.
- Stripping a field, header or URL part by its name (route params, header
  allowlists, a URL's query) is not this rule's: that is structure, not
  shape.

Check: `git grep -n -E 'xox|ghp_|sk-ant|AKIA|\[REDACTED\]|\[redacted\]'` in the
diff finds no new list outside `crates/platform/auth/secret_masking`.
