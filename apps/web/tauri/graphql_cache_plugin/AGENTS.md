# graphql_cache_plugin

Native Tauri IPC adapter for the normalized GraphQL cache: one locked
`cache-core` engine shared across webviews. Cache policy lives in
`crates/local_cache/cache_core`, storage in `crates/local_cache/cache_turso`. The web
side is `src/lib/graphql-cache/host/tauri-host.ts`.

## Start here

- `src/commands.rs`: IPC entrypoints, schema adoption, and change fanout.
- `src/engine.rs` + `src/engine/access.rs`: engine locking and turn scheduling
  (foreground, background, warming hydrate, idle).
- `src/engine/authority.rs`: CRM retirement and response-generation fencing
  under the owner lock.
- `src/sync.rs` + `src/engine/sync.rs`: the native streamed sync task.
- `src/engine/commits.rs` + `src/engine/abandon.rs`: background-write conflicts
  (`SUPERSEDED`) and abandoning timed-out reads.

## Gotchas

- Apply denial through the shared durable clear with queued commands retained; keep the existing transition IPC shape for older bundles.

- OTA bundles can't add native commands. Register each new command in
  `../src-tauri/src/lib.rs` and `apps/web/native-commands.json`, or make
  callers handle `Command … not found`.
- Adding fields to a strict DTO needs a new command name; never fall back to
  unscoped writes after a guarded failure.
- Accept an older bundle that omits `generation`, but reject stale supplied
  generations under the owner lock.
- Hold the owner lock across scoped hydration checks and writes. Resume
  incomplete retirement before serving live-view reads. Publish cached
  authority only after the storage commit, and never fail a committed write on
  post-commit I/O.
- Claim, defer, rollback, and queue inspection act on authored state and take
  no response generation.
- Keep `apps/web/tauri/Cargo.lock` in sync when shared client crates change,
  and run `cargo fmt` against the Tauri workspace manifest.
- Register the Soup task replay adapter when constructing the shared engine.
  Keep native and browser dependency-delta and cancellation policy identical.
- `graphql_cache_channel_timeline*` and `graphql-cache://channels-changed` serve the channel timeline; a binary without them makes the web host answer `unsupported`. A `channelCommit` write never runs in the background ([channel timeline cache](../../../../docs/architecture/channel-timeline-cache.md)).
- A settlement carries `errorCode: "LOCAL_COMMIT_FAILED"` when the server took the mutation and the commit failed here (mirrors `protocol.ts`); older binaries omit it, so its absence is an ordinary failure.

## Checks

From the repository root, with `SQLX_OFFLINE` unset:

- `nix develop .#tauri-linux --command cargo test --manifest-path apps/web/tauri/Cargo.toml -p graphql_cache_plugin`

Docs: `crates/clients/AGENTS.md`, `docs/architecture/streamed-cache-sync.md`.
