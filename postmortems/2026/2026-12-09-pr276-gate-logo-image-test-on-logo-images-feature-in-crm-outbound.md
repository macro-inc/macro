---
pr: 276
title: "fix(crm): gate logo-image test on logo_images feature in crm_outbound"
date: 2026-12-09
area: "crm"
crates:
  - "crm_outbound"
paths:
  - "crates/databases/crm/outbound/src/unfurl_resolver/test.rs"
severity: internal
source: written
---

# fix(crm): gate logo-image test on logo_images feature in crm_outbound

[#276](https://github.com/macro-inc/macro-internal/pull/276).

## Symptom

Running `cargo test -p crm_outbound` with default features failed to compile with unresolved imports for `crate::company_logo_images::StaticCompanyLogoImages` and `static_file_service_client::StaticFileServiceClient`.

## Root cause

In `crates/databases/crm/outbound/src/unfurl_resolver/test.rs`, `logo_file_lookup_retries_transient_404_and_accepts_unconfirmed_metadata` omitted the `#[cfg(feature = "logo_images")]` attribute present on the other three `StaticCompanyLogoImages` tests in the same module. Workspace CI compiles with `--all-features`, enabling `logo_images` and masking the missing gate during isolated default-feature builds.

## Fix

Added `#[cfg(feature = "logo_images")]` to `logo_file_lookup_retries_transient_404_and_accepts_unconfirmed_metadata` in `crates/databases/crm/outbound/src/unfurl_resolver/test.rs`.

## How it was found

Running `cargo test -p crm_outbound` locally with default features.

## Prevention

Verified `cargo test -p crm_outbound` builds and passes `unfurl_resolver` tests under default features, `--all-features`, and `--no-default-features`. No new automated CI job was added in this fix; per-crate default-feature test checks remain a workspace CI choice.

## Prior art

- [#13671](https://github.com/macro-inc/macro/pull/13671) `postmortems/2026/2026-12-04-pr13671-build-crm-without-its-ports-feature-again.md`: Always-compiled code in `crm` referencing a feature-gated module passes unified workspace CI and fails isolated builds.
- [#14478](https://github.com/macro-inc/macro/pull/14478) `postmortems/2026/2026-12-07-pr14478-declare-the-features-each-crates-own-build-and-tests-need.md`: Workspace feature unification in CI hides missing feature gates in single-crate test builds.
- [#13915](https://github.com/macro-inc/macro/pull/13915) `postmortems/2026/2026-12-04-pr13915-build-the-call-crate-without-its-ports-feature-again.md`: Gate every test and helper using an optional-feature module on the matching `#[cfg(feature = "...")]`.
- [#8748](https://github.com/macro-inc/macro/pull/8748) `postmortems/2026/2026-10-24-pr8748-gate-domain-helpers-on-the-feature-their-callers.md`: Verify reduced feature combinations under clippy after gating items.
