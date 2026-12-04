---
pr: 7009
title: "fix(agent-harness): give agents the prompt's thread and reply target"
date: 2026-09-25
area: "agent-harness"
crates:
  - "agent_harness"
  - "lexical-core"
  - "lexical-service"
  - "lexical_client"
paths:
  - "crates/agent_harness/src/domain/model.rs"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_harness/src/outbound/agent_prompt_composer.rs"
  - "crates/agent_harness/src/outbound/agent_prompt_composer/test.rs"
  - "crates/agent_harness/src/outbound/channel_prompt_context.rs"
  - "crates/agent_harness/src/outbound/channel_prompt_context/test.rs"
  - "crates/lexical_client/src/parse_markdown.rs"
  - "packages/lexical-core/tests/agent-context.test.ts"
  - "packages/lexical-core/transformers/xml/codecs.ts"
  - "packages/lexical-core/transformers/xml/index.ts"
  - "packages/lexical-core/utils/agent-context.ts"
  - "services/lexical-service/src/endpoints/agent-context.ts"
severity: user-facing
source: backfilled
---

# fix(agent-harness): give agents the prompt's thread and reply target

[#7009](https://github.com/macro-inc/macro/pull/7009), merged 2026-09-25.

## Symptom

When someone mentions an agent in a channel, the harness sends it the last 10 channel messages as one flat `Prior message 1..N` list. Every thread is mixed together, there are no message ids, and nothing marks the prompting message. So "@Cursor please fix" in one thread regularly fixes a bug from a different thread. In a busy channel, the thread being replied to can drop out of the window entirely.

## Root cause

_not recorded_

## Fix

The hidden `<m-agent-context>` node now holds structured XML instead of that list:

```xml
<conversation type="channel" id="…">
  <origin>This prompt was posted in a channel thread, …</origin>
  <reply_target kind="thread" thread="a">
    <note>The prompt was posted as a reply in the thread below. It is about that thread.</note>
  </reply_target>
  <thread root="a">
    <message id="a" author="user@example.com" author_id="macro|user@example.com" at="…">calendar popover scrolls the page behind it</message>
    <message id="a3" author="user@example.com" author_id="macro|user@example.com" at="…" mentioned_you="true">… please fix</message>
  </thread>
  <channel_background>
    <note>Other recent messages in this channel, outside the thread above, oldest first. Background only: they are not what the prompt is about.</note>
    <thread root="b">…</thread>
    <message id="c" …>anyone up for lunch?</message>
  </channel_background>
</conversation>
```

- **`<reply_target>`** says what the prompt answers:
  - `kind="quote"`: a quote-replied message, found with `/extract-reply` on the prompting message and included in full even when it's outside the window. A quote from another conversation is sent as its preview only.
  - `kind="thread"`: a reply inside a thread.
  - `kind="none"`: a top-level message, which answers no particular message.
- **`<thread>`**: the prompt's own discussion, read whole with `get_thread` from its root through the prompt. Long threads keep the root and the last 49 messages, marked `messages_omitted`.
- **`<channel_background>`**: the other recent channel messages, grouped by thread and labeled as background. For a top-level prompt they're the main context and appear as `<channel_recent>`.
- **Documents**: comment threads are unchanged in scope (the whole thread) and keep their `<anchor>`.

The harness (`channel_prompt_context.rs`) gathers the data. The `/agent-context` request now carries `replyTarget` / `promptMessageId` / `thread` / `channel` instead of `messages`. `lexical-core/utils/agent-context.ts` renders the XML as element trees through `buildXml`, the same fast-xml-parser `XMLBuilder` that the AI-editing document XML (`toXml`) uses, now exported beside it along with the `el` helper. The builder escapes all user text, so a message can't close or forge structure. Branching uses ts-pattern `match(...).exhaustive()`.

## How it was found

_not recorded_

## Prevention

- `cargo test -p agent_harness -p lexical_client`: 312 + 8 pass. New tests cover:
  - a thread reply with an unrelated bug posted later in another thread (the reported failure);
  - a top-level prompt;
  - a quote-reply to a message outside the window;
  - a quote from another conversation;
  - a failed quote lookup;
  - thread truncation.
- The composer test pins the JSON shape the Rust client sends to lexical-service.
- lexical-core: all 253 vitest tests pass, including the rewritten `agent-context.test.ts` (XML output, escaping, and the existing envelope-forging tests). lexical-service `tsc` passes.
- Ran the real lexical-service `/agent-context` handler on a request in the Rust client's exact shape. It returned 200 with the XML above.
- `just check`, `cargo fmt --check`, `cargo x deps --check` and `cargo x kafka-topics --check` pass. Clippy is clean on the changed crates' library code.
- **Not done:** an end-to-end `@cursor` run on a local stack.

## Prior art

_not recorded_
