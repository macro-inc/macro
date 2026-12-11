# feature_flags

Async flag loading for authenticated users or explicit global service contexts;
one load returns a stable `FlagSnapshot`, read synchronously after. Read
`README.md` first: load semantics, PostHog and flagPig request/response rules and errors.
Which flag gates which feature lives at the call site. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

- `posthog.rs` makes one `/flags` request per load and sends the `environment`
  person property; each composition root wires it with its config's
  `environment`.
- `posthog_local.rs` evaluates named boolean flags in memory from polled
  definitions and fails closed on any condition it doesn't support.
- Failure direction is per flag, chosen by the caller: `disable-soup-sync-stream`
  and `disable-memory-refresh` keep running on a failed read, while
  `hosted_runtimes` disables new surfaces on failures and missing flags.
- Agent accounts follow their creator's `enable-agent-teammates`.
- This crate reads no environment: each service's `MacroConfig` declares
  `FEATURE_FLAGS_SOURCE` and `FEATURE_FLAGS_REFRESH_SECS`, and its composition
  root builds one `FlagSettings` from them at startup. Pollers, local
  evaluation and consumer TTL caches take its `refresh()`; unset keeps each
  one's own interval. Never branch on `Environment::Local` to turn a flag on:
  local values live in flagPig.
- Composition roots build readers only through `FeatureFlagsClient` /
  `LocalFeatureFlags` (`outbound/src/source.rs`) and a `FlagSettings`, whose
  source picks PostHog or flagPig there, nowhere else; flagPig only in local.
- Reads take a `Flag`; `core/build.rs` generates one const per key in
  `feature-flags.json` (`feature_flags_core::flags`), so an undeclared read
  doesn't compile. Never add a `&str` read or any other `Flag` constructor,
  tests included: tests read declared consts, and a missing flag is a declared
  one the snapshot doesn't list. Each const carries its `dev` value, which
  readers in hosted dev answer whatever PostHog says
  (`FlagSnapshot::in_hosted_dev`), as the web app's development builds do;
  a flag without one asks PostHog. Nothing embeds or reads the file at run time.
