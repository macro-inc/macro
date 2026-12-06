---
pr: 13767
title: "fix(activity): name the CRM person or company a change was on"
date: 2026-12-04
area: "activity"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/activity/core/event.ts"
  - "apps/web/src/features/activity/primitives/entity-opener.test.ts"
  - "apps/web/src/features/activity/queries/decode.test.ts"
  - "apps/web/src/features/activity/queries/decode.ts"
  - "apps/web/src/features/crm/browser-test/merge-activity.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/merge-activity.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/ReadActivity.tsx"
  - "docs/agent-guide/activity.md"
  - "postmortems/2026/2026-12-04-pr13767-name-the-crm-person-or-company-a-change-was-on.md"
severity: user-facing
source: written
---

# fix(activity): name the CRM person or company a change was on

[#13767](https://github.com/macro-inc/macro/pull/13767), merged 2026-12-04.

## Symptom

On the Activity screen, a row about a CRM person or company never named it:
"You changed Regions · 5 changes" with no "on <person>", "You merged Old Co
into this", "You created this". The agent's activity card had the same rows,
and a CRM record in Most active had no name or icon.

## Root cause

The service records and serves CRM activity (`crm_contact`, `crm_company`),
but both web decoders, the GraphQL one and the agent tool's snake-case one,
listed only the older entity types and read the CRM ones as unsupported. A
row with an unsupported type drops its record and falls back to the
record-less phrase. The CRM merge work that brought these events to Activity
noted companies as "not among its entity types today" and moved on; nothing
excluded them on purpose.

## Fix

Both decoders read the two CRM types, which display as `CONTACT` and
`COMPANY` through the property entity display: the name from the record's
preview, the CRM icon, and a link to its page. The tool decoder moved next to
the GraphQL one so both are tested together.

## How it was found

The dev check of #13718: the Activity screen's rows for a throwaway person
had no "on <person>", on main as well.

## Prevention

Unit tests that both decoders read the CRM types and that a CRM row gets an
opener for its contact or company. The CRM Activity browser fixture now feeds
events with the type the service sends, rather than standing the person in
as a user, so its screen rows only name the person if the app reads CRM
types; a browser test at desktop and phone width checks "on Sam Rivera" and
"merged Old Co into Acme". Each fails on main.

## Prior art

- [#12153](https://github.com/macro-inc/macro/pull/12153): company merges left companies out of the Activity screen's feeds because they weren't among its entity types.
- [#13289](https://github.com/macro-inc/macro/pull/13289): added the person page's Activity section, which reads CRM events through its own query and never needed the decoders.
- [#6678](https://github.com/macro-inc/macro/pull/6678) postmortems/2026/2026-09-21-pr6678-preserve-live-entity-preview-subscriptions.md: Activity names its records through `usePropertyEntityDisplay`'s preview subscriptions, which CRM rows now use too.
