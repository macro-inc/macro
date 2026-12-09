---
name: feature-flags
description: Add, read, or remove a feature flag in the web app (`defineFlag`, PostHog, `ENABLE_*` env flags, `useFeatureFlag`, `isFeatureEnabled`, `ShowFeatureFlag`) or the Rust backend (`crates/platform/config/feature_flags`). Use when gating, rolling out, or killing a feature, or when asked to "flag it".
---

# Feature flags

Web registry: `apps/web/src/lib/core/constant/featureFlags.ts`. Backend: see
section 5. A flag is never an authorization check.

## 1. Remote or env-only?

| | Remote | Env-only |
|---|---|---|
| Source of truth | PostHog in deployed envs | `default`, optionally overridden by env |
| Discriminator | `key` present | no `key` |
| `env` | optional build override | optional override of `default` |
| `default` | omit / `undefined` to fall through to PostHog | required |
| Readers | `useFeatureFlag`, `ShowFeatureFlag`, `isFeatureEnabled` | `isFeatureEnabled` only |

Most product rollouts are **remote**. Use **env-only** when there is no PostHog
flag and never will be (compile-time / local kill switch).

Ask before assuming. If the user said "flag it" and did not mention PostHog,
prefer remote and confirm. The answer decides where the flag lives, not who
sees it: either way a new flag is usually on in dev (see `default` below).

## 2. Define it

Add one `defineFlag` next to its neighbors. Do not add `ENABLE_*_FLAG` /
`_OVERRIDE` / `ENABLE_*()` triples or a raw PostHog string at the call site.

- `key` (remote): kebab-case, named after the question (`enable-foo`,
  `disable-browser-turso-cache`). Export the object in matching camelCase
  (`enableFoo`).
- `env`: the name after `VITE_`, e.g. `'ENABLE_FOO'` → `VITE_ENABLE_FOO`.
- `default`: used when env is unset. Turn a new flag on in dev:
  `DEV_MODE_ENV` on an env-only flag; on a remote flag `onInDev`
  (`DEV_MODE_ENV || undefined`), not the boolean itself. If it must stay off in
  dev, say why in a comment above it. On a remote flag, `false` is a real
  override and **skips PostHog**. On-in-local only is
  `LOCAL_ONLY || undefined` (the Vite dev server and `just run_local
  --static-frontend` or `just stack` bundles).
- Never invert on the flag object. If the product question is "disable X",
  invert at the call site (`!isFeatureEnabled(disableX)`).
- Env-only exports that are used as `if (ENABLE_FOO)` must be the boolean:
  `defineFlag({ env, default }).enabled`. The object is always truthy.

```ts
export const enableFoo = defineFlag({
  key: 'enable-foo',
  env: 'ENABLE_FOO',
  default: DEV_MODE_ENV || undefined,
});

export const ENABLE_BAR = defineFlag({
  env: 'ENABLE_BAR',
  default: DEV_MODE_ENV,
}).enabled;
```

### Local override and precedence

The first of these that is set decides a flag:

1. the local override, which staff set per flag in the devtools Flags tab;
2. the build's `VITE_<env>` value;
3. `default`;
4. PostHog (remote flags only).

Devtools keeps the overrides in localStorage under
`macro:devtools:flag-overrides`: a JSON map of flag id (`key`, or `env` for an
env-only flag) to boolean. `defineFlag` reads it once at page load, so a change
applies after a reload, and a malformed value is ignored. A worker has no
localStorage, so a flag read there ignores the override. `listFlags()` returns
every defined flag with its env value and loaded override.

Every build honours the override for anyone who has the localStorage key.
`overridable: false` makes a flag ignore it: `enable-devtools` does, because
its gate takes a forced-on flag as a build that allows everyone.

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

A thin `useXFlag` wrapper around `useFeatureFlag(flag)` is fine when several
call sites share the same read. Compose flags in the wrapper (a sub-feature that
requires its parent feature), not on the flag object.

`useFeatureFlag` / `ShowFeatureFlag` take a `RemoteFlag`. Passing an env-only
flag is a type error.

## 4. Get the rollout right

These are the mistakes past flagged launches had to fix:

- **Loading is not off.** Until PostHog answers, `isFeatureEnabled` returns
  `false` and `useFeatureFlag` returns `{ loading: true }`. A cold deep link
  must wait for `loading` to clear rather than fall back to the off path (see
  the Activity route's `flagsLoaded` gate), or the page flashes or degrades.
  A build that never starts PostHog (no `VITE_POSTHOG_API_KEY`, or the Vite
  dev server) answers at once, as an unreachable PostHog does: every flag
  without a `default` or env override reads off, not loading (on for a reader
  that passes `enabledWhenUnreachable`).
- **Headless browsers get no flags.** PostHog answers a `HeadlessChrome`
  user agent with an empty flag list (not an error), so a Playwright or QA
  rig sees every flag off. Give the browser context a normal Chrome
  `userAgent` before checking flagged UI.
- **Read reactively** (FE-52): call `isFeatureEnabled` / `useFeatureFlag` inside
  a reactive scope, never snapshot it at mount or module load.
- **Gate every entry point**: routes, deep links, previews, copy-link,
  notifications, command menu, mobile surfaces, and agent/MCP tools that
  expose the feature, not just the main button.
- **Off keeps today's behavior.** A flagged change must leave the off path
  exactly as it was.
- **Keep the kill switch.** A remote flag that defaults on (`default: true`)
  can no longer be turned off from PostHog; use `undefined` so PostHog stays in
  control.

Dev and prod share one PostHog project and the same user IDs. To roll out to
dev only, target the person property `environment = dev`; a release
condition on user IDs alone also matches in prod. Web (`analytics.ts`) and
backend (`crates/platform/config/feature_flags`) both send `prod`, `dev`, or `local` (local
stacks); a web build in any other mode sends `unknown`. Put the condition in
the same release-condition set as the user IDs, as a person property: cohort
and group conditions ignore this override.

## 5. Backend

- **Per-user remote flags** use `crates/platform/config/feature_flags` (read its `README.md`):
  construct `PostHogFeatureFlags` once at the composition root, load one
  `FlagSnapshot` per authenticated user id, and read it synchronously. A failed
  load returns `Err`; the caller decides the fallback, explicitly. Wire the adapter and its config at the consuming service composition root.
- **A flag checked per event or per row** (thousands of loads an hour) uses
  `PostHogLocalFeatureFlags` instead: it polls the named flags' definitions
  with a project secret key (a second Doppler key) and evaluates them in
  memory. Keep such a flag's conditions to what it supports (person `email`,
  `distinct_id` or `environment`, a rollout percentage); anything else fails
  every load.
- **Every backend rollout or feature gate**, per user or for everyone, is a
  `crates/platform/config/feature_flags` flag, never a `MacroConfig`/Doppler boolean.
  `MacroConfig` holds real environment configuration (endpoints, credentials,
  capacities), not switches that turn features on. Remove the gate once its
  rollout is done.
- Keep the backend and web flag keys identical when both gate one feature.

## 6. Remove it

When a flag is fully rolled out, delete the `defineFlag`, every reader, and the
off path in the same change, and say which PostHog flag can be archived. A
rolled-out flag still hides its feature when the flag request fails or is
blocked, so remove it soon after rollout.

## Don't

- Migrate existing FLAG / OVERRIDE / string `useFeatureFlag` call sites unless
  you are already changing that flag or were asked to.
- Invent a second helper (`resolveFeatureFlag` for new flags, a global
  `flags.foo` map, `.use()` / `.Show()` on the object).
