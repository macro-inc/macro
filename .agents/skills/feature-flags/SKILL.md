---
name: feature-flags
description: Add, read, or remove a feature flag in the web app (`defineFlag`, PostHog, flagPig, `ENABLE_*` env flags, `useFeatureFlag`, `isFeatureEnabled`, `ShowFeatureFlag`) or the Rust backend (`crates/platform/config/feature_flags`). Use when gating, rolling out, or killing a feature, or when asked to "flag it".
---

# Feature flags

**One way to make a flag: in `feature-flags.json` and in PostHog, with the
same key, in the same change** (section 2); one way to delete it: from both
(section 6). Every key in the file exists in PostHog (project 299018) at all
times; PostHog may have more flags than the file. CI and an hourly run on
`main` check it. An undeclared flag doesn't compile
in either runtime: Rust reads take a `Flag`, and the only flags are the consts
generated from the file (`feature_flags_core::flags`); web reads take a
`FlagKey` (`keyof` the file). There is no runtime check; production asks
PostHog as is. On a local stack, flip flags with
`just flagpig set <key> on|off` / `unset <key>`, or devtools' Flags tab, and
keep them with `just flagpig save` (section 7): overrides live only in
flagPig and its git-ignored `feature-flags.json.local`.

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

## 2. Make it: the file and PostHog, in one change

1. Declare the key in `feature-flags.json` (sorted, one line per flag):

   ```json
   "enable-foo": {"description": "What turning it on does.", "local": true, "dev": true},
   ```

   - `description`: one sentence, what on means. Never whether or where code
     reads it: `checks/checks/python/feature_flag_readers.py` derives that
     from the code and fails on such a claim.
   - `local`: the value flagPig serves on a local stack (it seeds it on every
     start). Usually `true` for a feature being built, so local stacks see it.
   - `dev` (optional): the value hosted dev reads instead of PostHog, the same
     in the web app's development-mode builds (hosted dev, previews, the Vite
     dev server against hosted dev) and in services (`Environment::Develop`).
     Without it, hosted dev asks PostHog. Production never reads it; local
     stacks read `local` from flagPig.

2. Create the PostHog flag with the same key in project 299018, off
   (`"active": false`), in the same change. An agent uses the API with the
   admin key in `~/.config/posthog/personal-api-key` (never print it, never
   commit it); a person can use PostHog's UI. flagPig never talks to PostHog.

   ```sh
   jq -n --arg key enable-foo --arg name "What turning it on does." \
     '{key: $key, name: $name, active: false,
       filters: {groups: [{properties: [], rollout_percentage: 0}]}}' |
     curl -sS --fail-with-body -X POST \
       -H "Authorization: Bearer $(cat ~/.config/posthog/personal-api-key)" \
       -H 'Content-Type: application/json' --data-binary @- \
       https://us.posthog.com/api/projects/299018/feature_flags/ | jq '{id, key, active}'
   ```

   Rolling it out (turning it on, adding conditions) is a separate step:
   ask which rollout the user wants, and never change a production rollout
   without explicit permission.

3. Read it in the same change (section 3 or 5), and run
   `python3 checks/checks/python/posthog_feature_flags.py`: it must pass.

The checks:

- A key not in the file doesn't compile: a remote `defineFlag` key is a type
  error (`FlagKey`, from `apps/web/src/lib/feature-flags/declared.ts`, a type
  over the file: the bundle carries no list of flags; development-mode builds
  carry only the `dev` values, trimmed by the `featureFlagDevValues` Vite
  plugin, and production none), and a Rust read has no
  `feature_flags_core::flags` const (section 5). Asserting a string into a
  flag type (`as FlagKey`, `as RemoteFlag`) is refused by ast-grep
  (`ts/tsx-feature-flag-keys-never-asserted`).
- `checks/checks/python/posthog_feature_flags.py` (in `just check`, every
  PR's CI gate, and the hourly `PostHog flag drift` workflow on `main`, which
  posts to Macro Alerts) fails on a declared key PostHog lacks (a flag
  active, inactive or archived counts; a deleted one doesn't). PostHog flags
  the file doesn't declare are allowed: it lists them as a `note:` and
  passes. Locally it needs the PostHog key (a logged-in Doppler CLI or
  `DOPPLER_TOKEN` is enough), else it prints one `skipped:` line.
- `feature_flag_readers.py` (same places as the PR check) fails on a declared
  key no code reads (a Rust `feature_flags_core::flags::<KEY>`, a web
  `key: '<key>'` or `FlagKey`-typed `'<key>'`, outside tests). Its `UNREAD`
  list holds the PostHog flags no code reads yet, waiting for deletion; it
  only shrinks.

Then add one `defineFlag` next to its neighbors. Do not add `ENABLE_*_FLAG` /
`_OVERRIDE` / `ENABLE_*()` triples or a raw PostHog string at the call site.

- `key` (remote): kebab-case, named after the question (`enable-foo`,
  `disable-foo`). Export the object in matching camelCase
  (`enableFoo`). Nothing else: a remote flag has no `env`, `default`,
  `onInDev` or `LOCAL_ONLY` value. To have it on in hosted dev, set `dev:
  true` in `feature-flags.json` (web and services alike) or give the PostHog
  flag an `environment = dev` condition (section 4); locally it takes the
  file's `local` value.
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

### Overrides live in flagPig only

There are no browser-side overrides. `useFeatureFlag`, `ShowFeatureFlag`,
`isFeatureEnabled` and `featureFlagAnswer` all read the source alone, so they
always agree; an env-only flag is its `VITE_<env>` value, else `default`.
`listFlags()` returns every defined flag with its env value.

To override a remote flag, run a local stack and flip it in its flagPig
(devtools' Flags tab, flagPig's dashboard, or `just flagpig`; section 7).
Every runtime on the stack, the web app and the Rust services, reads
flagPig, so they all follow the override. Where there is no flagPig (hosted
dev, production) devtools' Flags tab is read only. The old localStorage key
`macro:devtools:flag-overrides` is deleted on page load.

The PostHog MCP (in the repo's MCP config) can look up existing flags and
their rollout. Create a new flag off, as section 2 says; don't change a
flag's rollout without asking which rollout the user wants, and never change
a production rollout without explicit permission.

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
flag is a type error. Every key-taking read (`defineFlag`, every
`FeatureFlagSource`'s `read` / `peek` / `payload`, the PostHog and flagPig
adapters included) takes a `FlagKey`, so a raw string read must be a declared
key too. Tests use declared keys as well.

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
PostHog: a local stack runs on the file's `local` values and its overrides.
A declared key missing in PostHog fails `checks/checks/python/posthog_feature_flags.py`
in CI and in the hourly drift run on `main`; PostHog-only flags don't.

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
  `dev` value, which the reader answers in hosted dev instead of PostHog, as
  the web app does (a flag without one asks PostHog); the file is
  never embedded or read at run time. Test fakes building a snapshot key it with
  `flag.key()`. There is no way to make an undeclared `Flag`, in tests
  either: tests read declared consts, and a missing flag is a declared one
  the snapshot doesn't list.
- **The source is config, not code.** `FEATURE_FLAGS_SOURCE`, a field of
  the service's own `MacroConfig` (the flag crate reads no environment),
  picks it: `posthog` (unset; dev and prod, origin `service_urls::PosthogUrl`)
  or `flagpig` (every local stack, origin `service_urls::FlagPigUrl`; refused
  outside local). Never
  branch on `Environment` to turn a flag on, and never add a
  `*_LOCAL_ROLLOUT` switch.
- **Locally, flags live in flagPig** (`tooling/flagpig`), shared by the web
  and every service, seeded from `feature-flags.json`'s `local` values: flip them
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

## 6. Remove it: the file and PostHog, in one change

When a flag is fully rolled out, delete the `defineFlag`, every reader, any
`@experimental <key>` JSDoc tags in `packages/sdk/src/` (checked by
`checks/checks/python/sdk_experimental_flags.py`), the off path and its
`feature-flags.json` entry (and its line in `feature_flag_readers.py`'s
`UNREAD`, if it is there) in one change, and delete the PostHog flag with the
same key once that change merges (deleting it before fails every other PR's
PostHog check, since the file still declares it; left in PostHog after, it
only shows as a note). An agent deletes it with the
admin key:

```sh
key=enable-foo
auth="Authorization: Bearer $(cat ~/.config/posthog/personal-api-key)"
api=https://us.posthog.com/api/projects/299018/feature_flags
id=$(curl -sS --fail-with-body -H "$auth" "$api/?search=$key" |
  jq -r --arg key "$key" '.results[] | select(.key == $key) | .id')
curl -sS --fail-with-body -X PATCH -H "$auth" -H 'Content-Type: application/json' \
  --data '{"deleted": true}' "$api/$id/" | jq '{id, key, deleted}'
```

(An archived flag doesn't show in `search`; find its id in PostHog's UI.)
A rolled-out flag still hides its feature when the flag request fails or is
blocked, so remove it soon after rollout.

## 7. Read and flip flags on a local stack (agents)

Use `just flagpig` from the repository root (inside `nix develop`), never the
dashboard: every command is non-interactive, takes `--instance <name>` and
`--json`, and exits 0 done, 1 refused (undeclared flag),
2 usage, 3 flagPig not answering (is the stack up?). To add a flag, make it
as section 2 says (a running stack picks it up on its next start).

An override (`set`, `unset`, `clear`, a flip in devtools or the dashboard)
takes effect at once and lasts until flagPig restarts; `save` writes the
overrides to the checkout's git-ignored `feature-flags.json.local`, the only
place overrides persist. flagPig reads that file at start and again when it
changes on disk: an edit by hand replaces the served overrides (unsaved
flips included). The file is a JSON object of declared keys to `true` or
`false`. A key no longer declared (a flag deleted since it was saved) is
ignored with a warning (`status`, the dashboard, flagPig's log) and dropped
on the next `save`; a malformed file stops flagPig at start, and is refused
(last overrides kept, `status` says why) while it runs. Every
instance of a checkout shares the file.

```sh
just flagpig --json get enable-foo        # {"key","enabled","source","local","description","saved"?,"sdkExperimental"?}
just flagpig set enable-foo on            # an override, now; unsaved
just flagpig save                         # keep the overrides in feature-flags.json.local
just flagpig unset enable-foo             # drop it: back to feature-flags.json's local value
just flagpig list                         # every flag; add --json to parse
just flagpig status                       # health, counts, the file and unsaved changes
just flagpig url                          # the dashboard, to give a person
```

| Command | Does |
| --- | --- |
| `list` | every declared flag: value, source (`override` or `declared`), its `local` value, its saved override |
| `get <key>` | one declared flag |
| `set <key> on\|off` | an override, which wins over the declared `local` value (unsaved) |
| `unset <key>` | drop the override: back to the declared `local` value (unsaved) |
| `save` | write the served overrides to `feature-flags.json.local` (none: remove it) |
| `clear` | drop every override (unsaved) |
| `revert` | drop unsaved changes: back to the saved overrides |
| `status` | health, counts by source, the overrides file, unsaved changes |
| `url` | the dashboard URL (works with the stack down) |

A flip reaches the open app and every service within about 2 seconds,
without a reload. The API behind it: `PUT /api/flags/<key>`
`{"enabled": bool}`, `POST /api/flags/<key>/reset`,
`POST /api/overrides/save|clear|revert`, `GET /api/overrides`, and
`GET /api/flags?detail=1` (each flag's `source`, `local`, `saved`, plus the
file's `file`, `overrides`, `unsaved`, `error`).

## Don't

- Migrate existing FLAG / OVERRIDE / string `useFeatureFlag` call sites unless
  you are already changing that flag or were asked to.
- Invent a second helper (`resolveFeatureFlag` for new flags, a global
  `flags.foo` map, `.use()` / `.Show()` on the object).
