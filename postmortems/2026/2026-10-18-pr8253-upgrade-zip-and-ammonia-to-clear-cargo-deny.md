---
pr: 8253
title: "fix(deps): upgrade zip and ammonia to clear cargo-deny advisories"
date: 2026-10-18
area: "deps"
crates:
  - "convert_service"
  - "docx_unzip_handler"
  - "workspace-hack"
paths:
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/workspace-hack/Cargo.toml"
  - "deny.toml"
  - "services/convert_service/src/process/test.rs"
  - "services/docx_unzip_handler/src/service/document/unzip.rs"
severity: user-facing
source: backfilled
---

# fix(deps): upgrade zip and ammonia to clear cargo-deny advisories

[#8253](https://github.com/macro-inc/macro/pull/8253), merged 2026-10-18.

## Symptom

_not recorded_

## Root cause

`cargo deny check` fails on every PR that touches Cargo manifests. The RustSec database now flags:

- `zip` 2.4.2 and 3.0.0 for RUSTSEC-2026-0367, -0368 and -0369. These affect `extract()` keeping SUID/SGID bits, creating symlinks that point outside the destination, and applying permissions through symlinks. Only `zip >= 9.0.0` is patched. `upload_extractor_lambda_handler` calls `extract_unwrapped_root_dir` on user-uploaded archives, so it was on the affected path.
- `ammonia` 4.1.7 for RUSTSEC-2026-0373, where CSS `URL("...")` bypasses URL filtering. Patched in 4.1.8 and 4.2.4.

## Fix

- **ammonia:** move the workspace requirement and lockfile to 4.1.8, the patched 4.1 release. This keeps a single html5ever/cssparser stack, whereas 4.2.4 would add a second one.
- **zip:** upgrade the workspace dependency from `=2.4.2` to `9.0.5`. It is a caret requirement now, so future 9.x security patches resolve without another pin bump. We keep 2.4.2's default feature set because zip 9's new default `ppmd` feature pulls in `ppmd-rust` (CC0-1.0 OR MIT-0), which `deny.toml` does not allow, and we never supported PPMd.
- **zip 9 API:** entry names are now fallible (`ZipResult<Cow<str>>`). `docx_unzip_handler` propagates the error, and a `convert_service` test helper unwraps it.
- **workspace-hack:** regenerated with `just hakari` for the new dependency graph.
- **deny.toml:** narrowly scoped ignores for the three zip advisories, with a note to remove them later. After the upgrade, the only vulnerable copy left is zip 3.0.0, a **build-dependency** of `utoipa-swagger-ui` 9. Its build script reads our vendored Swagger UI archive entry by entry with `by_index` and never calls the affected `extract()` APIs. No released `utoipa-swagger-ui` uses a patched zip: 10.x depends on zip ^8.6 and requires a major upgrade to `utoipa` 6. Upstream merged the zip 9 bump ([juhaku/utoipa#1645](https://github.com/juhaku/utoipa/pull/1645)) but has not released it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
