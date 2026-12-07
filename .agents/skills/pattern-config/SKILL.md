---
name: pattern-config
description: "How a Rust service gets its configuration, secrets, service URLs, and queue names here — MacroConfig, the env-var macros, macro_service_urls, macro_queues, and Doppler. Load before adding or reading a config value, secret, env var, service URL, or queue name, or when a service fails at startup on missing config."
---

# Config pattern

Each runtime has exactly one config source and a missing value fails startup.
The [config rule](../../rules/config-and-service-urls.md) (CS-14–18) is the
authority; this skill is the recipe.

| Kind of value | Where it lives | How code reads it |
| --- | --- | --- |
| Secret or per-environment setting (DB URL, API key, limits) | Doppler, delivered in ECS as `APP_SECRETS_JSON` | a field of the service's `#[derive(MacroConfig)]` struct |
| Another Macro service's URL, a public origin | `crates/platform/config/service_urls` (`service_url!`) | `XServiceUrl::new()` |
| An SQS queue name | `crates/platform/events/macro_queues` (`queue!`) | `XQueue::new()` |
| A third-party host with a local double | a typed URL in `service_urls` | same, `OVERRIDE_<NAME>` locally |
| A feature switch | PostHog / `crates/platform/config/feature_flags` | [`pattern-feature-flags`](../pattern-feature-flags/SKILL.md) |

## Role model

`services/contacts_service/src/config.rs`: one `#[derive(MacroConfig)]`
struct of typed `env_vars!` newtypes with defaults, loaded once at startup.

Don't copy: `std::env::var` reads, `FOO_SERVICE_URL` variables, or a `match` on
`Environment` to build a URL.

## Add a config value

1. Declare the type: `env_vars! { pub struct Foo; }` for required,
   `maybe_env_vars! { … }` for optional (`macro_env_var`). Reuse an existing type
   when one exists (`database_env_vars::DatabaseUrl`, `macro_auth::InternalApiKey`).
2. Add a field to the service's config struct and load it once in `main` with
   `macro_config::ConfigLoader::load::<Config>()`. Copy
   `services/contacts_service/src/config.rs` (`#[macro_config_default(…)]` for
   real defaults, `#[from_ref]`/`#[from_ref_all]` so consumers bound on
   `T: FromRef<Config>` instead of the whole struct).
3. Put the key, spelled exactly as in code, in Doppler for the service's `dev`
   and `prd` configs and in `local/lcl_personal`. Agents list this as a
   follow-up for the user; they don't write Doppler.
4. Add a `BootStubEnv` placeholder in
   `tooling/xtask/crates/xtask_local/src/local/local_env.rs` so `--no-doppler`
   boots.
5. The service's `src/doppler_config.rs` binary (copy contacts_service's) lets
   CI's `doppler_config` check compare code and Doppler.

## Add a service URL

`service_url!` entry with `local`/`dev`/`prod` → in-network
`OVERRIDE_<NAME>_URL` in `local_env.rs` (the `local` default is a host port,
wrong inside Docker) → the hand-copied tables: `infra/packages/shared/src/service_urls.ts`,
`apps/web/src/lib/core/constant/servers.ts`, `packages/sdk/src/config.ts`, and
any worker's `[env.*.vars]`. Details in
[new-service §5](../../../docs/guides/new-service.md#5-service-discovery).

## Gotchas

- In ECS, `MacroConfig` reads only `APP_SECRETS_JSON`. A Pulumi container
  `environment:` entry is invisible to it; a value infra generates must be
  written into Doppler (`infra/stacks/agent-harness-service` does this).
- `std::env::var` is banned by clippy; `macro_env_var` already names the
  variable in its error, so don't add `.context()` (CS-16). Older services do;
  don't copy that.
- Read config at startup, never in a handler (CS-15).
- No fallback chains: not "env var, else Doppler, else a constant". One
  source, loud failure ([CODING.md](../../../CODING.md): no parallel paths or
  fallbacks).
- Stable URLs never go in Doppler; Doppler is for secrets and
  infrastructure-generated addresses.
- Web, workers, and Lambdas have their own single source: `SERVER_HOSTS` and
  `defineFlag` on web, `[env.*.vars]` + `wrangler secret` on Cloudflare
  ([pattern-cloudflare-worker](../pattern-cloudflare-worker/SKILL.md)).

## Test

`cargo test -p macro_config` covers the loader. `cargo run -p <service> --bin
<service>_doppler_config` (where present, e.g.
`contacts_service_doppler_config`) checks names against Doppler. Boot the service
locally with `just run_local --no-doppler` to prove the stub is enough.
