---
pr: 10489
title: "fix(routines): send a draft again when its connection drops"
date: 2026-11-12
area: "routines"
crates:
  - "scheduled_action"
  - "web"
paths:
  - "apps/web/src/features/routines/queries/compose-routine.test.ts"
  - "apps/web/src/features/routines/queries/compose-routine.ts"
  - "apps/web/src/features/routines/queries/compose-step.ts"
  - "apps/web/src/features/routines/routine-ai-composer.tsx"
  - "apps/web/src/features/routines/routine-step-author.tsx"
  - "crates/scheduled_action/AGENTS.md"
severity: user-facing
source: backfilled
---

# fix(routines): send a draft again when its connection drops

[#10489](https://github.com/macro-inc/macro/pull/10489), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

A routine draft holds its HTTP request open until the drafter's first passing check, up to two minutes. In a traced failure on dev, the browser's request ended with `TypeError: Failed to fetch` after 33 s. No response arrived, and the drafting session was still healthy, mid-turn. The server saw the request drop. `Cleanup` in `crates/scheduled_action/src/domain/drafts.rs` then stopped and deleted that draft, as designed. The web app turned the dropped connection into its catch-all "Couldn't draft that routine. Please try again.", which reads as if the description failed.

Nothing on the server pointed at a cause: no deploy or restart, no 5xx at the load balancer, and longer requests on the same path succeed. The connection dropped between the browser and the gateway.

## Fix

- `requestDraft` (`apps/web/src/features/routines/queries/compose-routine.ts`) sends the draft once more, after one second, when its request got no answer. Chrome reports that as `NETWORK_ERROR`; other engines and the desktop app's native transport report it as `UNKNOWN_ERROR`, so both count. Errors the server answered (timeout, usage limit, payload too large) are not retried. Routine and step drafts both go through this function.
- If the second attempt gets no answer either, the dialog says "Lost the connection while drafting. Check your connection and try again." instead of the generic message.
- No second attempt once nobody waits for the draft: the New routine composer and the step author abort a signal when they close, and `requestDraft` checks it before sending again. A draft nobody opens would still cost a session and can create items.
- Each attempt starts inside the `routine.draft` span, so both requests join its trace. The span records `routine.draft.attempts`.
- Tests: retry then success, two unanswered attempts, and no retry for an error the server answered.
- `crates/scheduled_action/AGENTS.md` notes that the web composer retries a dropped draft.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/routines/queries/compose-routine.test.ts`

## Prior art

_not recorded_
