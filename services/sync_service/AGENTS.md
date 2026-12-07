# sync-service

Real-time collaboration for Documents and other collab surfaces: a Cloudflare
Worker (Rust compiled to wasm) hosting one Durable Object per collaborative
document ("room"), syncing Loro CRDT updates over WebSocket. Read `README.md`
(structure, Durable Object lifecycle, JWT auth, Bebop codegen) before changing
it; see also [sync router](../../docs/architecture/sync-router.md).

## Checks

From this directory, on Node.js 22.12+/24.x/26+ after `npm ci`
(`package-lock.json` is authoritative, not `bun.lock`): `just test`
(`worker-build`, then vitest and `cargo test`); `just test-no-alarm` for the
legacy feature selection.

## Gotchas

- Never `just deploy-dev`/`just deploy-prod` without explicit approval. Deploy
  support for a new frame (e.g. `PeerCommentUpdate`) before clients send it,
  and keep it safe for active Durable Objects still on the old code for a few
  minutes: an older worker must refuse an unknown frame without applying it.
- Durable Object memory evicts after 10 s idle even with open sockets;
  `src/keepalive.rs` keeps it warm, not WebSocket traffic.
- A room handles one request or message at a time (`mutation_barrier`): keep
  per-update work proportional to the update. `LoroDoc::diff`, `fork` and
  checkouts grow with history, and a backlog past 4.5 s fails connects (1006).
- Export snapshots via `DocumentState::export_compact_snapshot` or
  `document::shallow_snapshot`, never `ExportMode::ShallowSnapshot` directly.
  `/snapshot` with `mode: state` exports the current state only and names it
  in `x-document-version`; `mode` stays optional for older callers.
- Every path that writes operations maps its peers in D1 `peer_user_map`
  (history and blame depend on it; `tests/peer_authors.test.ts`). Never reuse
  an AI peer id (`src/ai_peer.rs`).
- Atomic reads and updates require a signed document grant even with an
  internal key; these are scoped sync JWTs, not app-session tokens.
- A stored-shape change for a non-document surface goes through
  `src/inbound/durable_object/surface_migration.rs`.
- Bumping `loro-crdt` touches `bun.lock`, `Cargo.lock` and this directory's
  `package-lock.json`; bumping `worker-build` also bumps the wasm-opt and
  esbuild versions prefetched in `docker/sync-service.Dockerfile`.
- A bundle input outside the workspace closure must be added to
  `.github/scripts/sync-worker-key.sh`, or CI may skip deploying a change.
- `migration-test-hooks` is test-only fault injection; never enable it in a
  deployed worker. `LEXICAL_SERVICE_AUTH_KEY` must match lexical-service
  (`just check-secrets <environment>`).
