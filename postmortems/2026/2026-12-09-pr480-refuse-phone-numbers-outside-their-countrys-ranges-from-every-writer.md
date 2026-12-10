---
pr: 480
title: "fix(crm): refuse phone numbers outside their country's ranges from every writer"
date: 2026-12-09
area: "crm"
crates:
  - "phone_number"
  - "crm_core"
  - "apps/web"
  - "apps/docs"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/core/phone.ts"
  - "apps/web/src/features/crm/core/pipeline-csv.test.ts"
  - "apps/web/src/features/crm/core/pipeline-csv.ts"
  - "apps/web/src/features/crm/primitives/pipeline-transfer.test.ts"
  - "apps/web/src/features/crm/primitives/pipeline-transfer.ts"
  - "checks/checks/python/phone_metadata_version.py"
  - "checks/tests/test_phone_metadata_version.py"
  - "crates/databases/crm/core/src/contact_phones.rs"
  - "crates/databases/crm/core/src/contact_phones/test.rs"
  - "crates/databases/crm/core/src/crm_csv.rs"
  - "crates/databases/crm/core/src/crm_csv/test.rs"
  - "crates/databases/crm/core/src/service.rs"
  - "crates/databases/crm/core/src/service/test.rs"
  - "crates/types/primitives/phone_number/AGENTS.md"
  - "crates/types/primitives/phone_number/Cargo.toml"
  - "crates/types/primitives/phone_number/metadata.min.json"
  - "crates/types/primitives/phone_number/src/lib.rs"
  - "crates/types/primitives/phone_number/src/numbering_plans.rs"
  - "crates/types/primitives/phone_number/src/numbering_plans/test.rs"
  - "crates/types/primitives/phone_number/src/test.rs"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): refuse phone numbers outside their country's ranges from every writer

[#480](https://github.com/macro-inc/macro-internal/pull/480).

## Symptom

The Add phone field refuses a number its country doesn't use, such as a North American area code starting with 1, but the same number saved without complaint through the phones API, the SDK, an agent or a CSV import, and then showed on the person like any other.

## Root cause

The field validates with libphonenumber-js `isValid()` over min metadata, while the server's `PhoneNumber::parse` only checked E.164 shape (`+` and 7 to 15 digits). #430 moved the field to the stricter rule without a server counterpart, so the two disagreed.

## Fix

`PhoneNumber::is_valid` ports libphonenumber-js's `parsePhoneNumberFromString('+…').isValid()` over a copy of the field's `metadata.min.json`. Replace and append refuse a new number it rejects, by position, unless the contact already has it; server and web CSV imports leave such a number out as an invalid cell and keep the person. The web import loads the rule when it reads a contact CSV, so libphonenumber-js stays out of the CRM chunks that bundle the CSV code. `phone_metadata_version.py` fails when `bun.lock` moves libphonenumber-js past the copied version.

## How it was found

Found while fixing the field (#430): the server's database rule and parser accept numbers the field now refuses.

## Prevention

`numbering_plans/test.rs` pins libphonenumber-js's verdicts for each code path (shared calling codes, leading digits, trunk prefixes, transform rules, non-geographic codes) and compiles every pattern in the metadata. The CRM tests cover the refusal, the saved-number exemption and the CSV skip, and fail without the check. The repository check keeps the copied metadata on the web's version. Before merging, the port matched libphonenumber-js on all 240,177 synthetic numbers compared.

## Prior art

- [#430](https://github.com/macro-inc/macro-internal/pull/430) `postmortems/2026/2026-12-09-pr430-refuse-letters-and-extra-digits-in-the-phone-field-and-mark-invalid-numbers.md`: moved the field to `isValid()` and left the server on shape only; this is its server half.
- [#275](https://github.com/macro-inc/macro-internal/pull/275) `postmortems/2026/2026-12-09-pr275-format-non-us-contact-phone-numbers-on-read-only-views.md`: the server and the web already handled phone numbers differently (grouping); a number the server stores must survive the client's parse.
- [#14948](https://github.com/macro-inc/macro/pull/14948) `postmortems/2026/2026-12-08-pr14948-fix-phone-sheet-backdrop-dismiss-and-trunk-like-area-codes.md`: trunk-like area codes must keep their digits; the port follows libphonenumber-js's prefix stripping, and its tests include one.
