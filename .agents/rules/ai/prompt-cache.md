---
description: "Within an agent session, everything a request sends before its newest message is append-only, so every call reads the conversation back from the provider's prompt cache."
paths:
  - "crates/ai/primitives/agent_loop/**"
  - "crates/ai/sessions/agent_inmem/**"
  - "crates/ai/sessions/agent_prompts/**"
globs: "crates/ai/primitives/agent_loop/**,crates/ai/sessions/agent_inmem/**,crates/ai/sessions/agent_prompts/**"
alwaysApply: false
---

# Keep a session's prompt append-only

Providers cache a request as a byte prefix in the order tools, system,
messages. Changing anything before the newest message invalidates the cache
from that point onward, billing everything after it at the uncached price:
one changed tool or system line on a 150k-token GPT-6 Astra ultrafast session
costs about $11.

- Never change a session's tools, system prompt or earlier messages between
  its calls or turns: no tool registered mid-session, no system section
  re-rendered per turn, no reasoning or signature dropped on replay.
- Put new context at the end, in the newest message (a notification for a
  newly connected integration or changed memory, docs on the request that
  needs them).
- Replay a turn in the same shape as its live requests sent it.
- A change that must reset the cache (model, effort or tier switch,
  compaction) is named as a `Reset` in the invariant suite,
  `agent_loop/src/test/agent_loop/test_prompt_prefix.rs`.

Check: `just rust-test -p agent_loop test_prompt_` passes (ignored cases track
known pre-fix breaks), and a change to how requests are built adds or updates
a case there.
