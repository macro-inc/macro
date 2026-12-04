---
pr: 7881
title: "fix(agent_harness_service): read the public static file base from macro_service_urls"
date: 2026-10-10
area: "agent_harness_service"
crates:
  - "agent_harness_service"
  - "macro_service_urls"
  - "static_file_service"
paths:
  - "crates/macro_service_urls/src/lib.rs"
  - "crates/macro_service_urls/src/test.rs"
  - "infra/packages/service/src/ecr.ts"
  - "infra/stacks/cloud-storage-cache/index.ts"
  - "services/agent_harness_service/src/config.rs"
  - "services/agent_harness_service/src/main.rs"
  - "services/static_file_service/src/api.rs"
  - "services/static_file_service/src/api/context.rs"
  - "services/static_file_service/src/api/file/put_presigned_url.rs"
  - "services/static_file_service/src/config.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent_harness_service): read the public static file base from macro_service_urls

[#7881](https://github.com/macro-inc/macro/pull/7881), merged 2026-10-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The harness now reads the browser-facing static file base from `macro_service_urls`, through a new `StaticFilePublicUrl`. Dev and prod no longer need any environment-specific variable.

- **`macro_service_urls`:** new `StaticFilePublicUrl`, the browser-facing base that file links are stamped with. `StaticFileServiceUrl` is still the address services call. The two differ on a local stack: containers reach the service in-network, while browsers go through the instance proxy. Dev and prod defaults are the same as `StaticFileServiceUrl`'s.
- **`agent_harness_service`:** `config::StaticFileServiceUrl` is deleted, and `public_base` comes from `StaticFilePublicUrl`. `StaticStorageBucket` is still read only in the `Local` + `LocalAwsUrl` branch.
- **`static_file_service`:** permalinks are built from `StaticFilePublicUrl` (resolved at startup into `AppState`) instead of a `static_file_service_url` config field that read plain `STATIC_FILE_SERVICE_URL`. The harness therefore matches exactly the base the service stamps. A plain `STATIC_FILE_SERVICE_URL` in Doppler, if one exists, is now ignored.
- **`xtask_local`:** sets `OVERRIDE_STATIC_FILE_PUBLIC_URL={frontend}/static-file` instead of plain `STATIC_FILE_SERVICE_URL`. `OVERRIDE_STATIC_FILE_SERVICE_URL` still points at `http://static-file-service:8080`.
- **ECR:** the lifecycle rule now keeps the 20 most recent untagged images instead of expiring them after one day, so the digest a rollback needs is still there. The same change is made in `infra/packages/service/src/ecr.ts`, which every service uses, and in `infra/stacks/cloud-storage-cache/index.ts`.

## How it was found

_not recorded_

## Prevention

- `cargo test -p macro_service_urls -p agent_harness_service -p static_file_service -p xtask_local`, including the new `static_file_public_url_parses` test, the `OVERRIDE_STATIC_FILE_PUBLIC_URL` assertion, and the updated `xtask_local` permalink tests.
- `cargo clippy` with CI's `-Dwarnings -Dclippy::disallowed_methods` on the same four packages.
- `cargo fmt --all -- --check`, `cargo x deps --check`, `just check`.
- `tsc --noEmit` for `infra/packages/service` and `infra/stacks/cloud-storage-cache`.
- **Skipped:** an end-to-end check on a local stack that an image uploaded to an agent session still resolves. Bringing up a full stack was too costly for this fix; the local wiring is covered by the `xtask_local` env tests.

## Prior art

_not recorded_
