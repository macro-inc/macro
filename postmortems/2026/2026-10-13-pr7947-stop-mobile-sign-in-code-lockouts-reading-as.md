---
pr: 7947
title: "fix(auth): stop mobile sign-in code lockouts reading as \"Invalid code.\""
date: 2026-10-13
area: "auth"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/browser-test/README.md"
  - "apps/web/src/features/auth/browser-test/auth.browser.e2e.ts"
  - "apps/web/src/features/auth/browser-test/fixture.tsx"
  - "apps/web/src/features/auth/components/otp-input.tsx"
  - "apps/web/src/features/auth/context/auth-context.tsx"
  - "apps/web/src/features/auth/primitives/email-login.ts"
  - "apps/web/src/features/auth/queries/auth-requests.ts"
  - "apps/web/src/features/auth/tests/fake-auth-context.ts"
  - "apps/web/src/features/auth/views/auth-view.test.tsx"
  - "apps/web/src/lib/service-clients/service-auth/client.test.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "docs/AGENT_GUIDE/login.md"
severity: user-facing
source: backfilled
---

# fix(auth): stop mobile sign-in code lockouts reading as "Invalid code."

[#7947](https://github.com/macro-inc/macro/pull/7947), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

A new user arriving from a mobile ad (Android Chrome, `/app/signup`) took about 4 minutes to get through the emailed-code step. Here's what the PostHog replay and Datadog show happened:

1. **Three code checks rejected.** At 23:03:19–23:03:28 UTC the user entered codes that didn't match. The auth service rejected each in about 10ms. Each miss was checked twice: once by the automatic submit on the sixth digit, and again by a Verify tap that re-sent the same rejected code. That's because the rejected code stayed in the boxes and Verify stayed enabled.
2. **Locked out.** That used up the auth service's limit of **5 code checks per minute per address**. From 23:03:36 every check returned **429**. Datadog logged `rate_limit_exceeded` six times, all with `count: 5`.
3. **Shown as "Invalid code."** The client mapped every non-OK response from `/oauth/passwordless/{code}` to `UNAUTHORIZED`, so the user saw "Invalid code." for the 429s.
4. **A new code didn't help.** The user went to "Change email" and requested a new code (23:03:54). It was still blocked, because the limit is per address, not per code.
5. **Success after waiting.** After about 96s idle, the lockout expired and the next submit succeeded (23:05:51).

Each time, the code field had also lost focus (it's disabled during the check), so the user had to tap the boxes again before retyping.

## Fix

- **Rate limit reported as a rate limit.** `passwordlessCallback` now maps 401 to an invalid code and 429 to `RATE_LIMITED`. Other statuses map to their real error, using the same convention as `sendMobileWelcomeEmail`. The auth contract gains a `rate-limited` result, which reads "Too many attempts. Wait a minute, then try again." and keeps the code for a retry.
- **Rejected codes are cleared.** An invalid code now empties the boxes, so neither the automatic submit nor Verify can spend another attempt on it. A pasted code also lands in an empty field.
- **Focus comes back.** `OtpInput` takes focus back when it's re-enabled after a check, so the phone keyboard returns for retyping.
- **Test support.** The fake auth backend enforces the same 5-attempt limit. The auth browser fixture gains `verifyLatency` so browser tests see the focus loss a real round trip causes.
- **Docs.** `docs/AGENT_GUIDE/login.md` now describes retry and rate-limit behavior.

Not changed: a new code still doesn't reset the per-address attempt counter on the backend. That's a security-policy decision for the auth service owners.

## How it was found

_not recorded_

## Prevention

- `bunx vitest run src/features/auth src/lib/service-clients/service-auth`: 73 passed. New tests cover the replay's sequence (wrong codes each followed by a Verify tap, then the right code within the limit), the rate-limit message, and status mapping in the client. The two new view tests fail against the old login logic.
- `bunx playwright test --config src/features/auth/browser-test/playwright.config.ts`: 11 passed in Chrome. The focus assertion fails without the `OtpInput` change when checks take 300ms.
- `bun run check` (tsc, biome, schema checks) and `just check`: clean.


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-20748874-d911-4cac-b57c-89f35301053e?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-20748874-d911-4cac-b57c-89f35301053e&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
