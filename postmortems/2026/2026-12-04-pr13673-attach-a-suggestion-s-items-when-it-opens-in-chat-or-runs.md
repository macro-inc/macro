---
pr: 13673
title: "fix(suggestions): attach a suggestion's items when it opens in chat or runs"
date: 2026-12-04
area: "suggestions"
crates:
  - "web"
  - "suggestions"
  - "mention_utils"
paths:
  - ".github/workspace-dep-closures.json"
  - "apps/web/src/features/suggestions/AGENTS.md"
  - "apps/web/src/features/suggestions/browser-test/fixture.tsx"
  - "apps/web/src/features/suggestions/context/suggestions-source.ts"
  - "apps/web/src/features/suggestions/primitives/feed.test.ts"
  - "apps/web/src/features/suggestions/primitives/feed.ts"
  - "apps/web/src/features/suggestions/suggestion-actions.test.ts"
  - "apps/web/src/features/suggestions/suggestion-actions.ts"
  - "apps/web/src/features/suggestions/suggestion-items.tsx"
  - "Cargo.lock"
  - "crates/ai/suggestions/suggestions/AGENTS.md"
  - "crates/ai/suggestions/suggestions/core/Cargo.toml"
  - "crates/ai/suggestions/suggestions/core/src/item_mentions.rs"
  - "crates/ai/suggestions/suggestions/core/src/item_mentions/test.rs"
  - "crates/ai/suggestions/suggestions/core/src/lib.rs"
  - "crates/ai/suggestions/suggestions/core/src/service.rs"
  - "crates/ai/suggestions/suggestions/inbound/tests/service/runs.rs"
  - "crates/comms/mention_utils/src/serialize.rs"
  - "crates/comms/mention_utils/src/serialize/test.rs"
  - "docs/agent-guide/home.md"
  - "postmortems/2026/2026-12-04-pr13673-attach-a-suggestion-s-items-when-it-opens-in-chat-or-runs.md"
severity: user-facing
source: written
---

# fix(suggestions): attach a suggestion's items when it opens in chat or runs

[#13673](https://github.com/macro-inc/macro/pull/13673), merged 2026-12-04.

## Symptom

Edit in chat or Open chat on a For you suggestion typed a prompt such as "Read the attached thread and list its open questions" into the agent composer with nothing attached, so the agent could not find those items. This happened in Auto and Chat mode. A background Run sent the same bare prompt to its hidden session.

## Root cause

The composer handoff passed only `suggestion.prompt` to `openChatWithInput`, and `run_prompt` in `suggestions_core` sent only the prompt text. Neither path read `suggestion.about`, the items generation had attached the prompt to. Both composer modes send the same draft, so the mode made no difference.

## Fix

Both paths now put a `<m-document-mention>` chip for each `about` item whose kind has one (every kind generation writes about does) before the prompt, the chip chat attaches for a mentioned item. Channel and email thread chips open at their message. On the web, chips are named and typed from previews, read while the server accepts on Open chat. A read is bounded at 1.5 s, falls back to the id, and nothing opens after an account switch. The server builds the same chips with empty names in `item_mentions.rs`.

## How it was found

A teammate reported that Edit in chat never attached the items its prompt named.

## Prevention

Unit tests cover the draft's chips, including failed, thrown and slow previews, the feed passing the draft through and refusing to open it after an account switch, and the run prompt starting with the item chips. The suggestions `AGENTS.md` files and the For you walkthrough now say that a prompt goes with its items.

## Prior art

- [#7305](https://github.com/macro-inc/macro/pull/7305): Ask AI drafts had to pass the whole draft through the new-session handoff. A handoff that carries only text drops context.
- [#5196](https://github.com/macro-inc/macro/pull/5196): explicit attachments go in the composer as mention chips. Chips are how the composer carries items.
- [#7009](https://github.com/macro-inc/macro/pull/7009): agents needed the prompting message and reply target named explicitly. Without them they could not find the message a request meant.
- [#8121](https://github.com/macro-inc/macro/pull/8121): thread attachments had to travel in the trigger payload to reach the first prompt.
- Pattern: text-only handoffs keep dropping the item and message references an agent needs.
