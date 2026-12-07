---
pr: 7340
title: "fix(website): allow same-origin framing so the homepage can embed /demo"
date: 2026-10-01
area: "website"
crates: []
paths:
  - "infra/stacks/website/index.ts"
severity: internal
source: enriched
---

# fix(website): allow same-origin framing so the homepage can embed /demo

[#7340](https://github.com/macro-inc/macro/pull/7340), merged 2026-10-01.

## Symptom

The homepage's embedded demo appeared as a broken frame in dev.

## Root cause

The website CloudFront policy used `X-Frame-Options: DENY` and `frame-ancestors 'none'`, blocking its own iframe.

## Fix

`infra/stacks/website/index.ts` allows same-origin framing with both headers. Cross-origin framing remains blocked.

## How it was found

The browser reported a `frame-ancestors` policy violation.

## Prevention

No new regression test added.

## Prior art

- [#7327](https://github.com/macro-inc/macro/pull/7327): carried the website header policy into the homepage deployment.
