---
pr: 11205
title: "fix(email-e2e): give the Focus worker's owners the Focus flag"
date: 2026-11-18
area: "email-e2e"
crates:
  - "email_e2e"
paths:
  - "Cargo.lock"
  - "crates/email_e2e/AGENTS.md"
  - "crates/email_e2e/Cargo.toml"
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/coverage/proofs.tsv"
  - "crates/email_e2e/src/focus.rs"
  - "crates/email_e2e/src/focus/test.rs"
  - "crates/email_e2e/src/stack.rs"
  - "crates/email_e2e/src/stack/focus_environment.rs"
  - "crates/email_e2e/tests/focus.rs"
severity: user-facing
source: backfilled
---

# fix(email-e2e): give the Focus worker's owners the Focus flag

[#11205](https://github.com/macro-inc/macro/pull/11205), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

The Focus worker now classifies an inbox only while its owner has the `enable-email-focus` flag, which it evaluates itself from PostHog's flag definitions, and it requires `POSTHOG_API_KEY` and `POSTHOG_FEATURE_FLAGS_SECURE_API_KEY` at startup. The email end-to-end harness gave it neither, so on every Focus stack the worker exited at startup with `MissingRequiredValue("POSTHOG_API_KEY")`: the four Focus scenarios failed, and the coverage job with them. The gate is intended, so the harness gives its owners the flag rather than the product skipping it.

## Fix

- The Focus stand-ins serve `GET /flags/definitions` in PostHog's shape, behind the project and secret keys the worker is given. The flag is on for every owner, unless a scenario turns it off for one with `FocusClassifier::turn_off_focus_flag_for(address)`. The worker reads the definitions on its first look at the linked inboxes (it looks once a minute, mail or not) and again only five minutes later, so a scenario turns the flag off before linking any inbox, and the call fails once they were read.
- The worker's environment points `POSTHOG_HOST` and the two keys at the stand-in, and drops `FOCUS_ENABLED_EMAIL_DOMAINS`, which the worker no longer reads.
- Unit tests read the stand-in with the worker's own `PostHogLocalFeatureFlags`: on for every owner by default, off for the one turned off, and no turning off after the read.
- A new scenario, `gmail_mail_of_an_owner_without_the_focus_flag_is_not_classified`: Bob's flag is off, Ada's on. The scenario waits until the worker says it left Bob's thread because he has no flag (`Stack::focus_skipped_without_flag`, which reads the worker's skip line, logged at debug for this one module); then Ada's mail arrives and is classified and pushed; Bob's never reached the model, has no verdict, is not on his Home and got no push. It is a check of F-027 on Gmail, and a proof: with `FlagEnrollment` answering enrolled for every owner, it failed both tries because the model was asked about Bob's mail.
- The crate guide and the stack's doc comments say how the flag is stood in, and that the worker looks at every linked inbox once a minute.

The browser suite and the full-stack tier don't run the Focus worker (their tests write Focus rows directly), so the flag doesn't reach them.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_e2e/tests/focus.rs`

## Prior art

_not recorded_
