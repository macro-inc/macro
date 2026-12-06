---
description: "Config, env vars, secrets, and service URLs have one source per runtime; never invent env vars or hardcode hosts."
alwaysApply: true
---

# Configuration and service URLs

Config has one source per runtime: no second source "just in case", no plain
env var fallback, no hardcoded host. A missing value fails startup loudly.
Reference lists: [service URLs](../../docs/development/service-urls.md).

## Rust services

- **CS-14** Read config only through `macro_config::MacroConfig` and the
  `macro_env_var` macros (`env_vars!` required, `maybe_env_vars!` optional);
  clippy bans `std::env::var`. Set up AWS and tracing with `macro_aws_config`
  and `macro_entrypoint`.
- **CS-15** Load config once at startup (`ConfigLoader::load`), never in handlers.
- **CS-16** Don't add `.context()` to env-var macro errors; they name the var.
- **CS-17** Doppler key names equal the env var names in code, exactly.
- **CS-18** Every new value goes into Doppler: the service's `dev` and `prd`
  configs (CI's `doppler_config` check) and `local/lcl_personal`, plus a
  `BootStubEnv` placeholder in `xtask_local` so `--no-doppler` boots.
- In ECS, `MacroConfig` reads only `APP_SECRETS_JSON` (the Doppler config). A
  Pulumi container `environment:` entry is invisible to it: write infra-made
  values into Doppler (see `infra/stacks/agent-harness-service`).

## Service URLs

- Stable service URLs and public OAuth/callback/app origins are typed in
  `crates/platform/config/service_urls` (`service_url!`, per `ENVIRONMENT`); call
  `XServiceUrl::new()`. Never declare a `FOO_SERVICE_URL` env var or match on
  `Environment` to build a URL. Queue names do the same in `crates/platform/events/macro_queues`.
- Third-party hosts with a test double are typed there too, as the provider's
  host everywhere, with two types when a browser also opens one.
  `TeammateRuntimeBucketUrl` is the only plain-http origin a Macro computer
  accepts, and only locally.
- The only override is `OVERRIDE_<SNAKE_NAME>` from the process environment,
  not Doppler; in-network local overrides live in `xtask_local`'s `local_env.rs`.
- A new or changed service URL updates every hand-copied table (listed in the
  doc above). Keep public OAuth identities apart from internal gateway routes.
- Doppler holds secrets and infrastructure-generated addresses, never stable
  URLs. Keep a removed Doppler URL field's value until rollback no longer
  needs it.

## Other runtimes

- **Web app:** hosts from `SERVER_HOSTS` (`servers.ts`), app origin from
  `getWebOrigin`; flags via `defineFlag` (`pattern-feature-flags` skill), not raw
  `VITE_ENABLE_*`; declare new `VITE_*` vars in `src/vite-env.d.ts`.
- **Cloudflare workers:** non-secret config in every `[env.*.vars]` block of
  `wrangler.toml`/`.jsonc` (named envs don't inherit) and
  `wrangler.docker.toml`; secrets via `wrangler secret put`, typed in the
  worker's env module.

Details: [new service guide](../../docs/guides/new-service.md),
[infrastructure guide](../../docs/development/infrastructure.md).
