---
pr: 7585
title: "fix(agents): replenish warm sessions after successful creation"
date: 2026-10-06
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/context/pending-session.ts"
  - "apps/web/src/features/block-agent/context/resolve-session-id.test.ts"
  - "apps/web/src/lib/queries/agent-session/warm.test.tsx"
  - "apps/web/src/lib/queries/agent-session/warm.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): replenish warm sessions after successful creation

[#7585](https://github.com/macro-inc/macro/pull/7585), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

After consuming a warmed session, the client cached `null` as fresh for five minutes. Repeated Home/Agents conversations then started cold. Preparing the replacement before the create request claimed its reservation could also hit the owner admission limit and cache another empty result.

Replenish an existing warm query after successful session creation, once the claim has released capacity. Active observers prepare one replacement; inactive queries wait for the next mount. Share preparation already in flight across navigation, preserve valid owner/configuration-specific reservations, and allow a failed initial preparation one retry after a later successful create. Empty/error results do not trigger a retry loop. This uses the existing bounded warming API and makes no model requests.

Validation:
- 37 focused query/session tests passed, covering claim-before-refill ordering, concurrent observers, navigation during preparation, expiry, failed requests, and owner/configuration mismatch. `just check` passed.
- All five independent QC reviews passed. The combined follow-up branch passed 217 affected frontend tests and the full web check (schemas, TypeScript, Biome); the subsequent failed-initial-query regression passed in the focused suite.
- Real browser runs through Home → Drive `c → a` → Agents confirmed that each create claimed exactly the reservation returned by the preceding background refill. No network errors. With the other separate follow-ups applied, Enter-to-visible-text paint estimates were 936 / 904 / 920 ms in those three samples. These are local warm samples, not production percentiles or an isolated estimate of this PR's benefit; provider outliers still exceed one second.
- Updated the AI app guide.

Follows the merged warming restoration #7580. Independent of the other open performance follow-ups (#7581, #7582, #7583, #7584).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/context/resolve-session-id.test.ts`
- `apps/web/src/lib/queries/agent-session/warm.test.tsx`

## Prior art

_not recorded_
