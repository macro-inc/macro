---
description: "Every feature flag is declared in feature-flags.json before code reads it; an undeclared read fails to compile (Rust) or type-check (web)."
alwaysApply: true
---

# Declare a feature flag before reading it

`feature-flags.json` at the repository root is the one list of PostHog flag
keys, equal to PostHog's flags (`posthog_feature_flags.py`). flagPig (local
stacks) serves only those flags, and the clients refuse any other key.

- Add the key there first: `description`, `default` (its value on a local
  stack) and optionally `dev`, a hosted-dev value: development-mode web
  builds read it instead of PostHog; hosted dev's Rust services read it only
  when PostHog has no such flag (PostHog's answer, on or off, wins).
  Then `defineFlag({ key })` (web) or read `feature_flags_core::flags::<KEY>`
  (Rust; one const per declared key, generated at build time).
- Both runtimes check declaration at compile time, with no runtime check:
  web reads take a `FlagKey` (`keyof` the file: `defineFlag`, `useFeatureFlag`,
  `isFeatureEnabled`, the source's `read`), Rust reads take a `Flag`, never a
  `&str`. An undeclared key is a type or compile error. Web code never calls
  posthog-js's flag API (`isFeatureEnabled`, `getFeatureFlag*`) outside
  `apps/web/src/lib/feature-flags/` (ast-grep
  `ts/tsx-feature-flags-through-source`).
- Flip flags on a local stack with `just flagpig set <key> on|off` and
  `just flagpig unset <key>` (back to the default); `just flagpig --json list`
  to read them. flagPig serves only the file's defaults and local edits; it
  never reads PostHog (the `posthog_feature_flags.py` CI check catches drift
  between PostHog and the file). Never add a local bypass in code.
- Every declared key has a reader in code, except the shrinking `UNREAD` list
  of PostHog flags awaiting deletion (`feature_flag_readers.py`). A
  `description` says what the flag controls, never whether code reads it.

Details: the `feature-flags` skill.

Check: every new flag key in the diff is in `feature-flags.json`.
