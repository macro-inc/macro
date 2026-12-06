---
pr: 13932
title: "fix(auth): hide the unusable hosted magic-link option"
date: 2026-12-04
area: "auth"
crates:
  - "fusionauth-instance-stack"
paths:
  - "infra/stacks/fusionauth-instance/hide-theme-magic-link.ts"
  - "infra/stacks/fusionauth-instance/theme-api.ts"
  - "infra/stacks/fusionauth-instance/update-theme-message.ts"
severity: user-facing
source: written
---

# fix(auth): hide the unusable hosted magic-link option

[#13932](https://github.com/macro-inc/macro/pull/13932).

## Symptom

The hosted sign-in page offered a magic link, but its email contained a code
that the hosted flow could not accept.

## Root cause

The authorize template exposed the passwordless option whenever the application
had passwordless enabled. Macro needs that application setting for its own
email-code sign-in, so disabling passwordless would break the working flow.

## Fix

Pass `passwordlessEnabled=false` only to the authorize template's alternative
login helper. A preview-first updater shares the existing theme API and fills
missing required defaults without replacing custom content. JSON Patch tests
reject stale reads before changing existing messages or templates. Unexpected
helper expressions fail closed instead of reporting that the link is hidden.
Merging the code does not apply the theme; the updater runs separately.

## How it was found

Inspection of the hosted flow, email-code API requirements, and theme source.

## Prevention

Verified the rendered login HTML before and after the authorized update and
compared saved theme snapshots. The application passwordless configuration
stays unchanged. No permanent test was added for the visibility-only change.

## Prior art

- [#10879](https://github.com/macro-inc/macro/pull/10879): theme saves must fill
  missing required keys and templates from the built-in theme.
- [#9299](https://github.com/macro-inc/macro/pull/9299): standalone theme changes
  preview first and guard existing content with JSON Patch tests.
