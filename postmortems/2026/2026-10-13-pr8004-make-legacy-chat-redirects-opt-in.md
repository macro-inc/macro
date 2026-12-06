---
pr: 8004
title: "fix(website): make legacy chat redirects opt-in"
date: 2026-10-13
area: "website"
crates: []
paths:
  - "infra/stacks/website/README.md"
  - "infra/stacks/website/index.ts"
severity: internal
source: enriched
---

# fix(website): make legacy chat redirects opt-in

[#8004](https://github.com/macro-inc/macro/pull/8004), merged 2026-10-13.

## Symptom

The production website deploy failed with `InvalidViewerCertificate`.

## Root cause

The distribution declared the legacy chat hostname as a CloudFront alias without including it on the configured certificate.

## Fix

`infra/stacks/website/index.ts` makes the legacy redirect opt-in and gates the CloudFront alias and DNS record together. The stack README documents the certificate requirement for enabling it.

## How it was found

The website deployment reported `InvalidViewerCertificate`.

## Prevention

`infra/stacks/website/README.md` records that the certificate must cover the optional alias.

## Prior art

None found.
