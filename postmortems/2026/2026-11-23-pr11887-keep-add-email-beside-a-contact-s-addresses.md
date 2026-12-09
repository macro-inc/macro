---
pr: 11887
title: "fix(crm): keep Add email beside a contact's addresses"
date: 2026-11-23
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/archive/contact-edit.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/archive/entity-preview.tsx"
  - "apps/web/src/features/crm/browser-test/archive/host-preview.tsx"
  - "apps/web/src/features/crm/browser-test/archive/preview-adapters.ts"
  - "apps/web/src/features/crm/components/contact-email-property.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): keep Add email beside a contact's addresses

[#11887](https://github.com/macro-inc/macro/pull/11887), merged 2026-11-23.

## Symptom

The Add email control could separate from the address pills, and a long address could overflow Record details.

## Root cause

The control and addresses did not wrap as one group in `contact-email-property.tsx`.

## Fix

Group the address pills and Add email together and truncate long addresses within the panel. Use a compact, labeled icon button once the first address exists.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/crm/browser-test/archive/contact-edit.browser.e2e.ts` and its preview fixture adapters.

## Prior art

None found.
