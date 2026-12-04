# sync-service

## What it is

Powers real-time collaboration on Documents and other collab surfaces
(spreadsheets, forms, canvas): a Cloudflare Worker (Rust compiled to wasm)
hosting one Durable Object per collaborative document ("room"), syncing Loro
CRDT updates over WebSocket.

## Start here

- `README.md`: structure, Durable Object lifecycle, JWT auth and Bebop
  codegen. Read it before changing this service.
- `src/inbound/durable_object.rs` + `src/inbound/durable_object/document_api.rs`:
  WebSocket handling, document state, alarm-driven snapshots;
  `src/inbound/durable_object/surface_api.rs` for non-document surfaces.
- `src/inbound/router.rs`, `src/inbound/worker.rs`: routing and the front
  worker's proxy/copy orchestration.
- `src/inbound/auth.rs`, `src/inbound/credentials.rs`: per-route grant
  extractors and JWT checks (tokens minted by `document_storage_service`).
- `src/domain/permissions.rs`, `src/domain/document.rs`,
  `src/domain/compact_snapshot.rs`: session policy, atomic updates, snapshots.
- `src/outbound/storage/`: snapshot and op-log persistence (feature-gated
  backends).

## Scope

- Not here: minting document-access JWTs → `document_storage_service`;
  document domain logic → its owning crate (e.g. `collab_surface`).

## Recipes

- Wire protocol: the repository-pinned Bebop generator; update service and
  collaboration package bindings (README); `build.rs` regenerates Rust.
- Non-document surface: `src/inbound/durable_object/surface_api.rs` →
  `src/domain/` → `src/inbound/durable_object/surface_migration.rs` if the
  stored shape changes.

## Checks

From this directory:

- `just test` (`worker-build`, then `npx vitest run` and `cargo test`).
- `just test-no-alarm` for the legacy feature selection.
- Node.js 22.12+/24.x/26+; install with `npm ci` (`package-lock.json` is
  authoritative, not `bun.lock`).

## Gotchas

- Never `just deploy-dev`/`just deploy-prod` without explicit approval. Wait
  five minutes after a manual deploy before publishing clients needing its
  protocol (Durable Object code-update deferral).
- Deploy support for a new frame (e.g. `PeerCommentUpdate`) before clients
  send it.
- Durable Object memory evicts after 10 s idle even with open sockets;
  `src/keepalive.rs` keeps it warm, not WebSocket traffic.
- A room handles one request or message at a time (`mutation_barrier`): keep
  per-update work proportional to the update. `LoroDoc::diff`, `fork` and
  checkouts grow with history, and a backlog past 4.5 s fails connects
  (close 1006).
- Export snapshots via `DocumentState::export_compact_snapshot` or
  `document::shallow_snapshot`, never `ExportMode::ShallowSnapshot` directly.
- Every path that writes operations maps its peers in D1 `peer_user_map`
  (history and blame depend on it); a new write path does the same
  (`tests/peer_authors.test.ts`). Never reuse an AI peer id
  (`src/ai_peer.rs`).
- Atomic reads and updates require a signed document grant even with an
  internal key; these are scoped sync JWTs, not app-session tokens.
- Bumping `loro-crdt` touches `bun.lock`, `Cargo.lock` and this directory's
  `package-lock.json`.
- Bumping `worker-build` means bumping the wasm-opt and esbuild versions
  prefetched in `docker/sync-service.Dockerfile`.
- A bundle input outside the workspace closure must be added to
  `.github/scripts/sync-worker-key.sh`, or CI may skip deploying a change.
- `migration-test-hooks` is test-only fault injection; never enable it in a
  deployed worker. `LEXICAL_SERVICE_AUTH_KEY` must match lexical-service
  (`just check-secrets <environment>`).

## Related

- Docs: `README.md`, `docs/architecture/sync-router.md`,
  `docs/development/running-locally.md` (local tracing)
