---
pr: 773
title: "fix(desktop): keep copied cookies out of the cookie-copy debug span"
date: 2026-12-10
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tauri/src-tauri/src/debug.rs"
  - "postmortems/2026/2026-12-10-pr773-keep-copied-cookies-out-of-the-cookie-copy-debug-span.md"
severity: internal
source: written
---

# fix(desktop): keep copied cookies out of the cookie-copy debug span

[#773](https://github.com/macro-inc/macro-internal/pull/773).

## Symptom

`debug_copy_cookies_to_origin` would have written the cookie values it copied,
session cookies included, into its debug span and log event on every call. The
function has no callers today, so the leak was latent.

## Root cause

Its `#[tracing::instrument]` attribute set `ret`, which records the return
value by `Debug`. The return value, `CopyCookieOutcome::SetCookies`, holds the
copied `HeaderValue`s, whose `Debug` prints each cookie in full.

## Fix

Drop `ret` from the attribute. The span keeps `src` and `dest`, the two origin
URLs, and its debug level; the cookies stay out of telemetry.

## How it was found

Code reading of `#[tracing::instrument]` attributes for arguments and return
values that print credentials.

## Prevention

#763 adds `checks/checks/python/telemetry_credentials.py`, which fails on `ret`
over a return type whose `Debug` prints a credential. It lists this site as an
exception, which goes stale and fails once this fix is on `main`, so the
exception is removed then.

## Prior art

- [#763](https://github.com/macro-inc/macro-internal/pull/763): skips credentials across service spans and logs and adds the check above; this site is left to this PR.
- [#7892](https://github.com/macro-inc/macro/pull/7892) `postmortems/2026/2026-10-11-pr7892-stop-recording-notification-payloads-on-tracing.md`: `#[tracing::instrument]` records whatever it is not told to skip; payload-bearing arguments were skipped explicitly.
- Pattern: `#[tracing::instrument]` defaults (unskipped arguments, `ret`) record values by `Debug`, so a credential-bearing type leaks unless the attribute leaves it out.
