---
pr: 6625
title: "fix(lexical-service): announce agent sessions with a reply-target parent"
date: 2026-09-20
area: "lexical-service"
crates:
  - "lexical-service"
paths:
  - ".github/workflows/web-app-check-main.yml"
  - "services/lexical-service/src/endpoints/extract-reply.test.ts"
  - "services/lexical-service/src/endpoints/extract-reply.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main/test.rs"
severity: user-facing
source: backfilled
---

# fix(lexical-service): announce agent sessions with a reply-target parent

[#6625](https://github.com/macro-inc/macro/pull/6625), merged 2026-09-20.

## Symptom

_not recorded_

## Root cause

Every agent-session announcement posted since 20:48 UTC today renders as **"Unknown Reply Target"** in channels (reported in `#pr-requests`).

#6443 (deployed to `lexical-service` via `deploy-lexical-service.yml` at 20:48:45Z) changed `ReplyTargetNode` from `channelId` to `parent: { type, id }`, but `services/lexical-service/src/endpoints/agent-announcement.ts` was not updated: it still passed `{ ...target, channelId }` into `$createReplyTargetNode`. The new constructor does `this.__messageParent = { ...parent }` with `parent === undefined`, so the endpoint serialized

```
<m-reply-target>{"parent":{},"targetMessageId":...}</m-reply-target>
```

`readReplyTargetData` rejects an empty parent, and the `I_REPLY_TARGET_NODE` transformer falls back to `Unknown Reply Target`. Reproduced byte-for-byte with the payload `agent_harness` sends.

`bun run check` in `services/lexical-service` fails on `main` with `TS2353: 'channelId' does not exist in type 'ReplyTargetData'`, but `web-app-check-main.yml` only type-checks `apps/web` and `packages/collaboration`, so CI passed.

## Fix

- `agent-announcement.ts`: build a `ReplyTargetParent` from the harness's `parent` (or a legacy `channelId`) and pass it through for channel and document targets alike. The old "chip alone for documents" branch predates the node supporting parents; the web `ReplyTarget` decorator already handles both.
- `extract-reply.ts`: response schema updated to the `parent` shape the node now emits (the Rust `ExtractedExplicitReplyWire` already decodes both).
- Regression tests for channel parent, legacy `channelId`, document parent, and missing parent, plus `extract-reply` endpoint tests.
- CI: add `bun run check` and `bun test src` for `services/lexical-service` to the Typecheck job (its path filter already covers `services/lexical-service/**` and `packages/**`).

## How it was found

_not recorded_

## Prevention

- `services/lexical-service`: `bun run check` clean; `bun test src` 14/14 pass (was failing type check on `main`).
- `just check` OK.
- Deploys automatically to dev + prod via `deploy-lexical-service.yml` on merge.



<div><a href="https://cursor.com/agents/bc-6f7eec3f-8339-4bae-9bd7-466885230027?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-6f7eec3f-8339-4bae-9bd7-466885230027&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
