---
name: feature-flags
description: Add, read, or remove a feature flag in the web app (`defineFlag`, PostHog, flagPig, `ENABLE_*` env flags, `useFeatureFlag`, `isFeatureEnabled`, `ShowFeatureFlag`) or the Rust backend (`crates/platform/config/feature_flags`). Use when gating, rolling out, or killing a feature, or when asked to "flag it".
---

# Feature flags

**Declare first.** `feature-flags.json` at the repository root lists every
PostHog key the code reads (section 2). An undeclared flag doesn't compile
in either runtime: Rust reads take a `Flag`, and the only flags are the consts
generated from the file (`feature_flags_core::flags`); web reads take a
`FlagKey` (`keyof` the file). There is no runtime check; production asks
PostHog as is. On a local stack, flip flags with
`just flagpig set <key> on|off` / `unset <key>` (section 7).

Web registry: `apps/web/src/lib/core/constant/featureFlags.ts`. Backend:
section 5. A flag is never an authorization check.

## 1. One interface, remote or env-only

Every remote flag read in the web app (desktop and mobile run the same bundle)
goes through one `FeatureFlagSource` (`apps/web/src/lib/feature-flags/`):

- **PostHog** (`posthog-source.ts`) in dev and prod builds: posthog-js, started
  by the analytics module.
- **flagPig** (`flagpig-source.ts`) on a local stack, selected by
  `VITE_FEATURE_FLAGS_SOURCE=flagpig` (the stack sets it) at
  `SERVER_HOSTS.flagpig`. Locally every flag comes from flagPig's dashboard
  (the stack prints its URL); a flip shows in the open app within a few
  seconds, without a reload. flagPig serves exactly the declared flags. An
  unreachable flagPig reads every flag off. The Vite dev server on its own
  with `VITE_FEATURE_FLAGS_SOURCE=flagpig VITE_LOCAL_SERVERS=flagpig` starts
  its own flagPig (a bun process on `:8486`, no container); a stack runs one
  per instance on the host.

| | Remote | Env-only |
|---|---|---|
| Source of truth | the flag source (PostHog, or flagPig locally) | `default`, optionally overridden by env |
| Discriminator | `key` present | no `key` |
| `env` / `default` | none: no build-time value, in any environment | `env` overrides `default` |
| Readers | `useFeatureFlag`, `ShowFeatureFlag`, `isFeatureEnabled` | `isFeatureEnabled` only |

Most product rollouts are **remote**. Use **env-only** only for a compile-time
switch that never becomes a PostHog flag (a local kill switch, a test-build
toggle).

Ask before assuming. If the user said "flag it" and did not mention PostHog,
prefer remote and confirm.

## 2. Declare and define it

First declare the key in `feature-flags.json` (sorted, one line per flag):

```json
"enable-foo": {"description": "What turning it on does.", "default": true, "dev": true},
```

- `description`: one sentence, what on means. Never whether or where code
  reads it: `checks/checks/python/feature_flag_readers.py` derives that from
  the code and fails on such a claim.
- `default`: its value on a fresh local stack (flagPig seeds it on every
  start). Usually `true` for a feature being built, so local stacks see it.
- `dev` (optional): a hosted-dev value, read two ways:
  - **Web:** deployed development-mode builds (hosted dev, previews, the Vite
    dev server against hosted dev) read it instead of asking PostHog, whatever
    PostHog says.
  - **Services** (`Environment::Develop`): a fallback. A flag PostHog's answer
    doesn't include at all (no such PostHog flag) reads `dev`; once PostHog
    has the flag, its answer, on or off, wins.

  Leave it out to follow PostHog there. Prod and local stacks never read it.

A remote `defineFlag` key not in the file is a type error (`FlagKey`, from
`apps/web/src/lib/feature-flags/declared.ts`, a type over the file: the bundle
carries no list of flags; development-mode builds carry only the `dev` values,
trimmed by the `featureFlagDevValues` Vite plugin, and production none), and so
is a Rust read of one: there is no `feature_flags_core::flags` const for it
(section 5). Nothing writes the file to PostHog; create the PostHog flag
yourself (section 4), off until rollout. PostHog's flags and the file's keys
must match exactly: `checks/checks/python/posthog_feature_flags.py` (in `just
check` and CI) fails on a declared key PostHog lacks and on a PostHog flag
(active or not, not deleted) the file doesn't declare. Locally it needs the
PostHog key (a logged-in Doppler CLI or `DOPPLER_TOKEN` is enough), else it
prints one `skipped:` line. `feature_flag_readers.py` (same places) fails on a
declared key no code reads (a Rust `feature_flags_core::flags::<KEY>`, a web
`key: '<key>'` or `FlagKey`-typed `'<key>'`, outside tests), so declare a key in
the change that reads it. Its `UNREAD` list holds the PostHog flags no code
reads yet, waiting for deletion; it only shrinks.

Then add one `defineFlag` next to its neighbors. Do not add `ENABLE_*_FLAG` /
`_OVERRIDE` / `ENABLE_*()` triples or a raw PostHog string at the call site.

- `key` (remote): kebab-case, named after the question (`enable-foo`,
  `disable-foo`). Export the object in matching camelCase
  (`enableFoo`). Nothing else: a remote flag has no `env`, `default`,
  `onInDev` or `LOCAL_ONLY` value. To have it on in hosted dev, set `dev:
  true` in `feature-flags.json` (always on for the web; for services only
  until PostHog has the flag) or give the PostHog flag an `environment = dev`
  condition (section 4); locally it takes the file's `default`.
- Env-only: `env` is the name after `VITE_`, e.g. `'ENABLE_BAR'` →
  `VITE_ENABLE_BAR` (declare it in `src/vite-env.d.ts`); `default` is used when
  it is unset (`DEV_MODE_ENV` for on in development builds).
- Never invert on the flag object. If the product question is "disable X",
  invert at the call site (`!isFeatureEnabled(disableX)`).
- Env-only exports that are used as `if (ENABLE_FOO)` must be the boolean:
  `defineFlag({ env, default }).enabled`. The object is always truthy.

```ts
export const enableFoo = defineFlag({ key: 'enable-foo' });

export const ENABLE_BAR = defineFlag({
  env: 'ENABLE_BAR',
  default: DEV_MODE_ENV,
}).enabled;
```

### Local override and precedence

A devtools local override, which staff set per flag in the Flags tab, wins
over everything else: over the source for a remote flag, over `VITE_<env>` and
`default` for an env-only flag. It is a per-browser choice, not a local-stack
bypass: on a local stack, flip flags in flagPig.

Devtools keeps the overrides in localStorage under
`macro:devtools:flag-overrides`: a JSON map of flag id (`key`, or `env` for an
env-only flag) to boolean. `defineFlag` reads it once at page load, so a change
applies after a reload, and a malformed value is ignored. A worker has no
localStorage, so a flag read there ignores the override. `listFlags()` returns
every defined flag with its env value and loaded override.

Every build honours the override for anyone who has the localStorage key.
`overridable: false` makes a flag ignore it: `enable-devtools` does, because
its gate must not open without the permission.

The PostHog MCP (in the repo's MCP config) can look up existing flags and
their rollout. Don't create or change a PostHog flag without asking which
project and rollout the user wants, and never change a production rollout
without explicit permission.

## 3. Read it

```ts
const foo = useFeatureFlag(enableFoo); // component: foo().enabled
<ShowFeatureFlag flag={enableFoo}>{...}</ShowFeatureFlag>
isFeatureEnabled(enableFoo)            // queries, helpers, env-only
```

Read only through these (or `featureFlagAnswer` for "off" vs "not answered
yet"); never call posthog-js or fetch flagPig yourself. Outside
`apps/web/src/lib/feature-flags/`, ast-grep
(`ts/tsx-feature-flags-through-source`) refuses `posthog.isFeatureEnabled`
and `posthog.getFeatureFlag*`; a harness that needs a raw read uses
`featureFlagSource().read(key)`. A thin `useXFlag`
wrapper around `useFeatureFlag(flag)` is fine when several call sites share
the same read. Compose flags in the wrapper (a sub-feature that requires its
parent feature), not on the flag object.

`useFeatureFlag` / `ShowFeatureFlag` take a `RemoteFlag`. Passing an env-only
flag is a type error. Every key-taking read (`defineFlag`, the source's
`read` / `peek` / `payload`) takes a `FlagKey`, so a raw string read must be
a declared key too.

Tests: a unit test that needs a flag on mocks `isFeatureEnabled` for that key
(`.test.ts`), or, in a `.test.tsx`, stubs `VITE_FEATURE_FLAGS_SOURCE=flagpig`
and `VITE_LOCAL_SERVERS=flagpig` with a stubbed `fetch` as the fake flagPig
(`lib/analytics/posthog.test.tsx`). Browser suites without a stack serve flags
from `apps/web/tests/flagpig-fake.ts` (`fakeFlagPig` in the suite's Vite
config, `routeFlagPig` for one page).

## 4. Get the rollout right

These are the mistakes past flagged launches had to fix:

- **Loading is not off.** Until the source answers, `isFeatureEnabled`
  returns `false` and `useFeatureFlag` returns `{ loading: true }`. A cold deep
  link must wait for `loading` to clear rather than fall back to the off path
  (see the Activity route's `flagsLoaded` gate), or the page flashes or
  degrades. A build that never starts PostHog (no `VITE_POSTHOG_API_KEY`)
  answers at once, as an unreachable source does: every flag reads off, not
  loading (on for a reader that passes `enabledWhenUnreachable`). Both sources
  start from the flags they saw on the last load, so code that decides once at
  boot sees those on a first visit only after a reload.
- **Headless browsers get no PostHog flags.** PostHog answers a
  `HeadlessChrome` user agent with an empty flag list (not an error), so a
  Playwright or QA rig against hosted dev sees every flag off. Give the browser
  context a normal Chrome `userAgent` before checking flagged UI.
- **Read reactively** (FE-52): call `isFeatureEnabled` / `useFeatureFlag` inside
  a reactive scope, never snapshot it at mount or module load.
- **Gate every entry point**: routes, deep links, previews, copy-link,
  notifications, command menu, mobile surfaces, and agent/MCP tools that
  expose the feature, not just the main button.
- **Off keeps today's behavior.** A flagged change must leave the off path
  exactly as it was.

Dev and prod share one PostHog project and the same user IDs. To roll out to
dev only, target the person property `environment = dev`; a release
condition on user IDs alone also matches in prod. Web (`analytics.ts`) and
backend (`crates/platform/config/feature_flags`) both send `prod`, `dev`, or `local` (local
stacks); a web build in any other mode sends `unknown`. Put the condition in
the same release-condition set as the user IDs, as a person property: cohort
and group conditions ignore this override. flagPig never reads
PostHog: a local stack runs on the file's defaults and local edits. Drift
between PostHog and the file is caught by the CI check
(`checks/checks/python/posthog_feature_flags.py`).

## 5. Backend

- **One interface.** Consumers are generic over `FeatureFlags` /
  `ServiceFeatureFlags` (`crates/platform/config/feature_flags`, read its
  `README.md`). The composition root builds one `FlagSettings` at startup
  and the one reader with
  `feature_flags_outbound::FeatureFlagsClient::new(&settings, key, timeout)`
  (`::optional` when the key is optional), loads one `FlagSnapshot` per
  authenticated user id (or service context) and reads it synchronously. A
  failed load returns `Err`; the caller decides the fallback, explicitly.
  Never construct `PostHogFeatureFlags` or `FlagPigFeatureFlags` yourself.
- **Read a declared `Flag`, never a string.** `snapshot.is_enabled(flag)`,
  `variant(flag)`, `get(flag)`, `DefaultOffFlag { key: flag, .. }` and
  `LocalFeatureFlags::new(.., &[flag], ..)` take a
  `feature_flags_core::Flag`. `feature_flags_core`'s build script generates
  one const per key in `feature-flags.json` (`enable-foo` →
  `feature_flags_core::flags::ENABLE_FOO`), so an undeclared key is a compile
  error, and Cargo rebuilds when the file changes. A feature may alias one
  (`pub const FOO_FLAG: Flag = flags::ENABLE_FOO;`). Each const carries its
  `dev` value, which the reader answers in hosted dev only for a flag
  PostHog doesn't list (PostHog's answer wins when it has one); the file is
  never embedded or read at run time. Test fakes building a snapshot key it with
  `flag.key()`; `Flag::undeclared` (feature `test-utils`) is for tests of
  the flag crate's own adapters only.
- **The source is config, not code.** `FEATURE_FLAGS_SOURCE`, a field of
  the service's own `MacroConfig` (the flag crate reads no environment),
  picks it: `posthog` (unset; dev and prod, origin `service_urls::PosthogUrl`)
  or `flagpig` (every local stack, origin `service_urls::FlagPigUrl`; refused
  outside local). Never
  branch on `Environment` to turn a flag on, and never add a
  `*_LOCAL_ROLLOUT` switch.
- **Locally, flags live in flagPig** (`tooling/flagpig`), shared by the web
  and every service, seeded from `feature-flags.json`'s defaults: flip them
  with `just flagpig` (section 7) or its dashboard (the stack's startup
  summary prints the URL). It serves only declared flags; an undeclared read
  doesn't compile. No local bypass in code. Details: the Feature flags section of
  `docs/development/running-locally.md`.
- **A flag checked per event or per row** (thousands of loads an hour) uses
  `feature_flags_outbound::LocalFeatureFlags::new` instead: with PostHog it
  polls the named flags' definitions with a project secret key (a second
  Doppler key) and evaluates them in memory. Keep such a flag's conditions to
  what it supports (person `email`, `distinct_id` or `environment`, a rollout
  percentage); anything else fails every load.
- **Every backend rollout or feature gate**, per user or for everyone, is a
  `crates/platform/config/feature_flags` flag, never a `MacroConfig`/Doppler boolean.
  `MacroConfig` holds real environment configuration (endpoints, credentials,
  capacities), not switches that turn features on. Remove the gate once its
  rollout is done.
- Keep the backend and web flag keys identical when both gate one feature.
- **Anything that polls or caches flags** (`polling::run`, local evaluation,
  a TTL cache) takes the `FlagRefresh` from `FlagSettings::refresh()` (the
  config's `FEATURE_FLAGS_REFRESH_SECS`) and uses
  `refresh.or(its_own_interval)`. Unset in dev and prod; local stacks set
  `FEATURE_FLAGS_REFRESH_SECS=2`.

## 6. Remove it

When a flag is fully rolled out, delete the `defineFlag`, every reader, the
off path and its `feature-flags.json` entry in the same change, and say which
PostHog flag must be deleted: until it is, the PostHog flag check fails. Take
the key off `feature_flag_readers.py`'s `UNREAD` if it is there. A
rolled-out flag still hides its feature when the flag request fails or is
blocked, so remove it soon after rollout.

## 7. Read and flip flags on a local stack (agents)

Use `just flagpig` from the repository root (inside `nix develop`), never the
dashboard: every command is non-interactive, takes `--instance <name>` and
`--json`, and exits 0 done, 1 refused (undeclared flag),
2 usage, 3 flagPig not answering (is the stack up?). To add a flag, declare it
in `feature-flags.json` (a running stack picks it up on its next start).

```sh
just flagpig --json get enable-foo        # {"key","enabled","source","default","description"}
just flagpig set enable-foo on            # your value wins until unset or a fresh state file
just flagpig unset enable-foo             # back to feature-flags.json's default
just flagpig list                         # every flag; add --json to parse
just flagpig status                       # health and counts
just flagpig url                          # the dashboard, to give a person
```

| Command | Does |
| --- | --- |
| `list` | every declared flag: value, source (`local` edit or `declared` default), default |
| `get <key>` | one declared flag |
| `set <key> on\|off` | a local value, which wins over the declared default |
| `unset <key>` | drop the local value: back to the declared default |
| `status` | health, counts by source |
| `url` | the dashboard URL (works with the stack down) |

A flip reaches the open app and every service within about 2 seconds,
without a reload.

## Don't

- Migrate existing FLAG / OVERRIDE / string `useFeatureFlag` call sites unless
  you are already changing that flag or were asked to.
- Invent a second helper (`resolveFeatureFlag` for new flags, a global
  `flags.foo` map, `.use()` / `.Show()` on the object).
