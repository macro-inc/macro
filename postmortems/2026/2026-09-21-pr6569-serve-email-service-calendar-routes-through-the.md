---
pr: 6569
title: "fix(infra): serve email-service /calendar routes through the gateway"
date: 2026-09-21
area: "infra"
crates: []
paths:
  - "infra/stacks/email-service/service.ts"
severity: internal
source: enriched
---

# fix(infra): serve email-service /calendar routes through the gateway

[#6569](https://github.com/macro-inc/macro/pull/6569), merged 2026-09-21.

## Symptom

Calendar push notifications stopped arriving after the email service gateway migration, leaving sync to the five-minute poll.

## Root cause

The old public service host was removed, and the shared gateway only routed the email prefix to the service.

## Fix

Add `/calendar` and its subpaths to the gateway patterns in `infra/stacks/email-service/service.ts`. The service's calendar webhook now has a reachable gateway path.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#6202](https://github.com/macro-inc/macro/pull/6202): Part of the email service gateway migration.\n- [#6258](https://github.com/macro-inc/macro/pull/6258): Part of the migration that removed the old public host.
