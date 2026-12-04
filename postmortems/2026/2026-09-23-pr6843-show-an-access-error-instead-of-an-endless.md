---
pr: 6843
title: "fix(agents): show an access error instead of an endless spinner for sessions you cannot open"
date: 2026-09-23
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentSessionPane.tsx"
  - "apps/web/src/features/block-agent/agent-session-provider.tsx"
  - "apps/web/src/features/block-agent/component/Block.tsx"
  - "apps/web/src/features/block-agent/component/session-read-hosts.test.tsx"
  - "apps/web/src/features/block-agent/context/AgentSessionContext.tsx"
  - "apps/web/src/features/block-agent/context/create-agent-session.test.tsx"
  - "apps/web/src/features/block-agent/context/create-agent-session.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.test.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.ts"
severity: user-facing
source: backfilled
---

# fix(agents): show an access error instead of an endless spinner for sessions you cannot open

[#6843](https://github.com/macro-inc/macro/pull/6843), merged 2026-09-23.

## Symptom

Opening an agent-session link you are not a participant of showed a spinner forever (reported by seamus@, rahul@, wolf@ for the session julia@ shared in #bug-reports, 2026-09-23, `01a0ced3-b839-75ee-bc9b-7b0a11ce0789`).

Prod telemetry: `GET /agent-harness/agent-sessions/{id}` and `/log` return **401** for any user with no `entity_access` row for the session (by design, `crates/entity_access/.../agent_session_access.rs`). The web client's `fetchAndFold` rejects, and `create-agent-session.ts` flips `loadFailed()` — so the `LoadErrorPanel` behind it in `AgentSessionPane` *should* have rendered.

## Root cause

`session()` in `create-agent-session.ts` returned `resource.latest`. In Solid, `latest` on a resource that has **never resolved** falls through to `read()`, which rethrows the load error on every read (`if (err !== undefined && !pr) throw err`). The pane reads `session()` for its title, outside the `loadFailed()` gate. With no `ErrorBoundary` above the pane, the rethrow escapes Solid's update queue during the same batch in which the `<Suspense fallback={<LoadingComposer />}>` in `AgentsView` was decrementing its pending count — the queue is abandoned, the Suspense never swaps its fallback back out, and an unhandled rejection is all that is left.

Reproduced in a component test (`create-agent-session.test.tsx`): before the fix the DOM stays on the fallback and the test fails with the unhandled `agent session log could not be fetched` rejection; after the fix the error state renders.

## Fix

- `session()` reads as `undefined` once `resource.error` is set, so surfaces can render their error state. The failure is still reported through `loadFailed()`.
- A 401/403 from the harness (`UNAUTHORIZED` / `FORBIDDEN` result codes) is surfaced as a typed `AgentSessionAccessDenied`, exposed as `accessDenied()` on the handle and context.
- `AgentSessionPane` (agents view) and `Block` (document block) show "You don't have access to this session" for that case, with no Retry — a retry would get the same 401. Other failures keep the existing `LoadErrorPanel` with Retry.

## How it was found

_not recorded_

## Prevention

- `bunx vitest run src/features/agents-view src/features/block-agent src/lib/core/agent-session/AgentSession.test.ts` — 468 passed, including 3 new component tests (`create-agent-session.test.tsx`) and 1 new unit test (`AgentSession.test.ts`).
- `just check` — passes (biome; oxlint/ast-grep warnings are pre-existing, warn-only lines).
- `bunx tsc --noEmit` — only error is the pre-existing `@solid-primitives/stream` resolution failure in `dictation/browser/audio-recorder.ts`, present on `origin/main` in this worktree.
- Not exercised in a browser: reproducing needs a second account that is not a participant of a dev session.

## Prior art

_not recorded_
