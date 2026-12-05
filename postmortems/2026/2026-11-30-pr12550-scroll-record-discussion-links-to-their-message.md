---
pr: 12550
title: "fix(crm): scroll record Discussion links to their message"
date: 2026-11-30
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.test.tsx"
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.test.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/stage-requirements.tsx"
  - "apps/web/src/features/crm/company-discussion-section.tsx"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/crm-merged-record.test.ts"
  - "apps/web/src/features/crm/crm-merged-record.ts"
  - "apps/web/src/features/crm/crm-record-block.ts"
  - "apps/web/src/features/crm/discussion-sections.test.tsx"
  - "apps/web/src/features/crm/route-adapter.ts"
  - "apps/web/src/features/crm/views/company-detail.tsx"
  - "apps/web/src/features/crm/views/contact-detail.tsx"
  - "apps/web/src/features/crm/views/contact-discussion-section.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): scroll record Discussion links to their message

[#12550](https://github.com/macro-inc/macro/pull/12550), merged 2026-11-30.

## Symptom

Links to CRM discussion messages could highlight the message without scrolling to it,
especially on phones or after following a merged record link.

## Root cause

The mobile adapters did not consume the message from scoped pane search, and
survivor-split reuse could lose the target. Discussion scrolling could also run before
late pipeline cards above it changed the layout.

## Fix

`apps/web/src/features/crm/crm-record-block.ts` gives both phone adapters the scoped
comment target. `crm-merged-record.ts` forwards a fresh seek to an existing survivor
split. The discussion sections wait for record and pipeline layout readiness before
scrolling.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/crm-merged-record.test.ts` and `discussion-sections.test.tsx`
cover target handoff and scroll readiness. The company and contact block adapter tests
cover phone navigation.

## Prior art

- [#12151](https://github.com/macro-inc/macro/pull/12151): Preserves tab and message data in merged-record links.
- [#12145](https://github.com/macro-inc/macro/pull/12145): Adds navigation from an old contact to its surviving record.
- [#12159](https://github.com/macro-inc/macro/pull/12159): Routes linked record tabs on phones.
