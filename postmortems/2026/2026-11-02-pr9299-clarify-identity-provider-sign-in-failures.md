---
pr: 9299
title: "fix(auth): clarify identity provider sign-in failures"
date: 2026-11-02
area: "auth"
crates: []
paths:
  - "infra/stacks/fusionauth-instance/README.md"
  - "infra/stacks/fusionauth-instance/constants.ts"
  - "infra/stacks/fusionauth-instance/theme-ids.ts"
  - "infra/stacks/fusionauth-instance/update-theme-message.ts"
severity: internal
source: backfilled
---

# fix(auth): clarify identity provider sign-in failures

[#9299](https://github.com/macro-inc/macro/pull/9299), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Identity-provider validation failures display a generic administrator message on the hosted sign-in page, leaving users without a recovery path when they try an additional Gmail inbox.

## Fix

- Set one theme message to conditional recovery guidance: return to Macro and use Continue with email with the original account email, or contact support.
- Provide one standalone script that reads the existing message bundle, replaces or adds that single-line entry, and patches the bundle. Preview is the default; explicit apply uses a JSON Patch test to prevent overwriting an intervening edit.
- Share the existing theme IDs through a configuration-only map used by the updater and Pulumi; local and unsupported stacks still have no configured theme ID.
- Document application and rollback. Authentication behavior, reconciliation checks, and Pulumi resource configuration are unchanged.

The copy and existing theme layout are shown in these isolated FusionAuth 1.69.4 screenshots: [before](https://gab-dev.tail90e751.ts.net/auth-error-message/before.png), [after](https://gab-dev.tail90e751.ts.net/auth-error-message/after.png), [mobile](https://gab-dev.tail90e751.ts.net/auth-error-message/mobile.png).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
