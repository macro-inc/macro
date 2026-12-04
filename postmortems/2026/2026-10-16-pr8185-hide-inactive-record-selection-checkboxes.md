---
pr: 8185
title: "fix(crm): hide inactive record selection checkboxes"
date: 2026-10-16
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/views/record-item-list.tsx"
  - "apps/web/src/features/entity/composed/list-entity/narrow-inbox-layout.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): hide inactive record selection checkboxes

[#8185](https://github.com/macro-inc/macro/pull/8185), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

CRM email rows displayed a selection checkbox without selection state or a handler, so clicking it did nothing and blocked opening the email.

## Fix

- Hide selection checkboxes in CRM record lists (Emails, Files, Calls, and References).
- Honor `hideCheckbox` in compact email rows and keep their icons visible on touch devices.
- Document the behavior in the CRM app guide.

Visual proof (Tailscale access required): [desktop](http://100.118.55.19:8715/desktop.png), [phone](http://100.118.55.19:8715/phone.png), [tablet](http://100.118.55.19:8715/tablet.png).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
