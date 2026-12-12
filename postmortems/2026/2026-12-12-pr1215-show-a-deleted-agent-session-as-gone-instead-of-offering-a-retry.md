---
pr: 1215
title: "fix(agents): show a deleted agent session as gone instead of offering a retry"
date: 2026-12-12
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/agent-session/AgentSession.ts"
  - "apps/web/src/lib/core/agent-session/load-telemetry.ts"
  - "apps/web/src/features/block-agent/context/create-agent-session.ts"
  - "apps/web/src/features/block-agent/agent-session-provider.tsx"
  - "apps/web/src/features/block-agent/component/SessionLoadFailure.tsx"
severity: user-facing
source: written
---

# fix(agents): show a deleted agent session as gone instead of offering a retry

[#1215](https://github.com/macro-inc/macro-internal/pull/1215).

## Symptom

Opening a deleted agent session (or a stale link to one) showed "Unable to
load this agent session" with a Retry button that failed every time. Each
attempt was a failed `agent.session.load` span marked as an error, so the
same ids repeated in the error count.

## Root cause

`fetchAndFold` turned a 404 for a session this tab had not just created into
a generic `Error`. The provider's `loadRetryable` excluded only access
denied, so the 404 was offered a retry, and the load span recorded it, and
every refusal, as an error.

## Fix

A 404 outside the just-created window throws `AgentSessionNotFound`; the
handle exposes `notFound`, `loadRetryable` excludes it, and a shared
`SessionLoadFailure` panel says the session was deleted or is no longer
available, without Retry. A reread of a recently viewed row that answers 404
drops it from recently viewed, as a refusal does, and the cached transcript is
forgotten. The load span ends with outcome `not_found` or `access_denied`
and no error.

## How it was found

Production error logs: failed `agent.session.load` spans repeating on the
same session ids. Reading `fetchAndFold` showed the 404 fall-through.

## Prevention

Unit tests in `AgentSession.test.ts` (404 → `AgentSessionNotFound`, HTTP
error stays generic, span outcomes without errors) and
`create-agent-session.test.tsx` (`notFound` on first load and on a reread).
A definitive answer from the server (401/403/404) gets its own error type
and outcome; only transport and server faults are retryable errors.

## Prior art

[#7791](https://github.com/macro-inc/macro/pull/7791) split the
just-created race (`AgentSessionNotReady`) from real refusals and chose a
retry for other 404s; this narrows that retry to faults.
[#11350](https://github.com/macro-inc/macro/pull/11350) is the inverse
mistake in channels (server faults shown as access denied).
