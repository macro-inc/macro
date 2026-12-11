---
pr: 875
title: "fix(crm): declare the multi-inbox flag"
date: 2026-12-11
area: "crm"
crates:
  - "feature-flags"
paths:
  - "feature-flags.json"
severity: ci
source: written
---

# fix(crm): declare the multi-inbox flag

[#875](https://github.com/macro-inc/macro-internal/pull/875).

## Symptom

Repository checks / Python checks, and with it the CI gate, failed on every pull request opened or pushed after the `enable-crm-multi-inbox` flag was created in PostHog.

## Root cause

`posthog_feature_flags.py` requires PostHog's flags to equal the keys in `feature-flags.json`, in both directions. The flag was created in PostHog for a dev rollout while the only declaration of it was in a pull request that had not merged, so every other branch had a PostHog flag it did not declare.

## Fix

Declare the flag on main, defaulting off, so nothing changes at runtime. The private-records entry's description now says that flag is on in dev.

## How it was found

Another team's pull requests went red on the check, and its log named the undeclared flag.

## Prevention

None added in code. Declare a flag on main before creating it in PostHog; a default-off declaration is inert. Open pull requests pick up the declaration only after a rebase or a new push, not a rerun, because a rerun keeps the old merge commit.

## Prior art

None found.
