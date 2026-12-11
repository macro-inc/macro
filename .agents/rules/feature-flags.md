---
description: "A feature flag is made in feature-flags.json and in PostHog (same key) in one change, and deleted from both; every declared key exists in PostHog (PostHog may have more); an undeclared read fails to compile (Rust) or type-check (web)."
alwaysApply: true
---

# Make a feature flag in feature-flags.json and PostHog, together

`feature-flags.json` at the repository root is the one list of flag keys
code may read. Every key in it exists in PostHog (project 299018) at all
times; PostHog may have more flags than the file. flagPig (local
stacks) serves only those flags, and the clients refuse any other key.

- **Make one** in one change: declare it in the file (`description`,
  `local`: the value flagPig serves on a local stack, optionally `dev`),
  create the PostHog flag with the same key, off (an agent: the API with the
  admin key in `~/.config/posthog/personal-api-key`, never printed; the
  skill has the command), and read it: `defineFlag({ key })` (web) or
  `feature_flags_core::flags::<KEY>` (Rust; one const per declared key,
  generated at build time).
- **Delete one** from both: the file entry and every reader in one change,
  and the PostHog flag (the skill has the command) when it merges.
- `dev` is what hosted dev reads instead of PostHog, the same in the web app
  and in services; a flag without it asks PostHog. Production never reads
  it.
- Both runtimes check declaration at compile time, with no runtime check:
  web reads take a `FlagKey` (`keyof` the file: `defineFlag`,
  `useFeatureFlag`, `isFeatureEnabled`, every `FeatureFlagSource`), Rust reads
  take a `Flag`, never a `&str`, and nothing, tests included, constructs an
  undeclared `Flag`. Never assert a string into a flag type (`as FlagKey`;
  ast-grep `ts/tsx-feature-flag-keys-never-asserted`). Web code never calls
  posthog-js's flag API outside `apps/web/src/lib/feature-flags/` (ast-grep
  `ts/tsx-feature-flags-through-source`).
- `posthog_feature_flags.py` fails when a key in the file is missing in
  PostHog, in every PR's CI gate and hourly on `main` (alerting Macro
  Alerts); PostHog-only flags print as a note and pass. Every declared key has a reader in code, except the shrinking
  `UNREAD` list of PostHog flags awaiting deletion
  (`feature_flag_readers.py`). A `description` says what the flag controls,
  never whether code reads it.
- Flip flags on a local stack with `just flagpig set <key> on|off` and
  `just flagpig unset <key>` (back to `local`), or devtools' Flags tab;
  `just flagpig save` keeps them in the git-ignored `feature-flags.json.local`,
  the only place overrides live (no browser-side overrides);
  `just flagpig --json list` to read them. flagPig never reads PostHog.
  Never add a local bypass in code.

Details: the `feature-flags` skill.

Check: every new flag key in the diff is in `feature-flags.json` and in
PostHog; every removed one is gone from the file (and deleted in PostHog
after merge).
