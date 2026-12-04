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
source: backfilled
---

# fix(website): make legacy chat redirects opt-in

[#8004](https://github.com/macro-inc/macro/pull/8004), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The production website deploy fails with `InvalidViewerCertificate` because its CloudFront distribution includes `chat.macro.com`, while the served certificate covers only `macro.com` and `www.macro.com`. CloudFront validates every alias when updating the distribution, so the optional chat redirect blocks unrelated site updates.

Make legacy chat hostnames opt-in through `website-infra:enableChatRedirect` (default `false`). Gate each chat CloudFront alias and its Route 53 record together, keeping the primary website domains and app routing unchanged. The stack README documents the certificate prerequisite for opting back in. The next deployment removes the chat aliases and records unless explicitly enabled.

Failed deployment: https://github.com/macro-inc/macro/actions/runs/38468257548/job/115540427331

Validation:
- `just check`
- Full infrastructure TypeScript check (`bun run check` from `infra`)
- Infrastructure Biome check
- Nine isolated Pulumi mock runs covering prod/dev/preview with chat configuration unset, false, and true; verified aliases, DNS records, primary domains, app routes, and cache invalidation registration

Live Pulumi preview was unavailable because this environment has no Pulumi access token.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
