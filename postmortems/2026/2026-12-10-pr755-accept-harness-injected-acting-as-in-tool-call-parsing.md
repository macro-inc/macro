---
pr: 755
title: "fix(web): accept harness-injected acting_as in tool call parsing"
date: 2026-12-10
area: "web"
crates:
  - "web"
  - "agent_prompts"
paths:
  - "apps/web/scripts/generate-dcs-tools.ts"
  - "apps/web/src/features/block-agent/component/parts/MacroToolCall.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/MacroToolCall.tsx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/tool.ts"
  - "apps/web/src/lib/service-clients/service-cognition/native-actor-deserialization.test.ts"
  - "crates/ai/sessions/agent_prompts/src/delegating.md"
severity: user-facing
source: written
---

# fix(web): accept harness-injected acting_as in tool call parsing

[#755](https://github.com/macro-inc/macro-internal/pull/755).

## Symptom

Live `Delegate` tool calls stayed permanently stuck on the compact `delegate-preparing-row` fallback (`PulsingStar`) and never rendered the `Delegate.tsx` card (spinner, model tier badge, `Open`, `Stop`, entity chips, summary). Every other `spends_owner_access` native tool whose input schema is `.strict()` also failed frontend tool-call deserialization when the harness injected `acting_as`.

## Root cause

`GatedToolSet::request_schemas()` in `crates/ai/sessions/agent_inmem/inbound/src/rig_engine.rs` injects `"acting_as": "owner" | "requester"` into the model's tool schema for gated native tools at runtime, so streamed ACP `tool_call` frames include `acting_as` in `detail.input`. Meanwhile, `apps/web/scripts/generate-dcs-tools.ts` compiles Rust tool input structs (which omit `acting_as`, except `ExecuteCode`) into `.strict()` Zod objects in `generated/tools/schemas.ts`. `deserializeToolCall()` in `generated/tools/tool.ts` rejected the unrecognized `acting_as` key, leaving `call()` permanently `undefined` in `MacroToolCall.tsx`.

## Fix

Added `stripInjectedActor()` and a fallback parse in `deserializeTool()` inside `apps/web/scripts/generate-dcs-tools.ts` and regenerated `generated/tools/tool.ts`. For `direction === 'call'`, the normal `.safeParse()` runs first (preserving declared `acting_as` on `ExecuteCode`); only if that fails and top-level `acting_as` is strictly `'owner'` or `'requester'` does it strip that single key and retry `.safeParse()`, keeping `.strict()` rejection for invalid `acting_as` values and all other unknown keys. Also upgraded `MacroToolCall.tsx`'s `delegate-preparing-row` fallback to Macro's native `Spinner` with an 82px height-matched card skeleton, and reconciled the conflicting immediate-reply rule in `crates/ai/sessions/agent_prompts/src/delegating.md`.

## How it was found

Observed live on dev agent sessions where delegated tool calls remained stuck on the preparing star row instead of mounting `Delegate.tsx`.

## Prevention

Added `apps/web/src/lib/service-clients/service-cognition/native-actor-deserialization.test.ts` covering `Delegate`, `StopRun`, `MessageRun`, `ReadRun`, `SearchRuns`, other gated native tools, `ExecuteCode` preservation, and strict rejection of invalid `acting_as` or unknown keys; and unmocked component tests in `apps/web/src/features/block-agent/component/parts/MacroToolCall.test.tsx` verifying `MacroToolCall` mounts `Delegate.tsx` when `acting_as` is present.

## Prior art

- [#14284](https://github.com/macro-inc/macro/pull/14284) postmortems/2026/2026-12-06-pr14284-run-macro-s-executecode-when-it-carries-the-turn-id.md: Harness-injected tool arguments (`turn_id`) were rejected by a strict consumer refusing unknown fields; strip or accept harness-added envelope fields everywhere calls are parsed.
- [#5124](https://github.com/macro-inc/macro/pull/5124) postmortems/2026/2026-07-23-pr5124-surface-call-records-in-listentities.md: When `generate-dcs-tools.ts` emits Zod schemas stricter than what models actually send, `deserializeToolCall` silently fails and hides the registered tool card, so normalize parse-to-render schemas in `generate-dcs-tools.ts`.
- [#4641](https://github.com/macro-inc/macro/pull/4641) postmortems/2026/2026-07-08-pr4641-ai-tool-schema-mismatches-doc-routing-tag-colors.md: Generated frontend Zod schemas rejected valid runtime tool payloads and caused tool cards to drop to fallback rendering; keep wire payloads and generated frontend tool schemas aligned.
- [#12334](https://github.com/macro-inc/macro/pull/12334) postmortems/2026/2026-11-28-pr12334-give-executecode-s-acting-as-the-plain-role-enum.md: Divergence between harness-injected `acting_as` (`add_actor_schema`) and Rust-derived tool schemas broke tool-call validation; keep `acting_as` handling consistent across every schema producer and consumer.
- [#7667](https://github.com/macro-inc/macro/pull/7667) postmortems/2026/2026-10-06-pr7667-confirm-link-details-in-conversation.md: `generate-dcs-tools.ts`'s generated `deserializeTool` already normalizes incoming tool JSON (`bookingLinkHistory`) before `parser[direction].safeParse`, showing the existing hook point for payload normalization before strict Zod parsing.
