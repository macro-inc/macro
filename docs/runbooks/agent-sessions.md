# Agent session alerts

Runbook for the monitors in
[`monitors/agent-sessions.ts`](../../infra/stacks/monitoring/monitors/agent-sessions.ts)
and the Agent sessions dashboard it graphs on. Span fields are described in
[`crates/ai/sessions/agent_session/README.md`](../../crates/ai/sessions/agent_session/README.md).

## Tool failures

More than a fifth of agent session tool calls failed in the last hour. One
span per call counts: the agent loop's `execute_tool` span, or the ACP
harness's for an external runtime, both carrying `gen_ai.conversation.id`.

1. **Which tools.** The "Tool failure rate by tool" widget. One tool far above
   the rest is the usual shape; every tool at once points at the harness or a
   service they all call.
   A harness call with no reported tool name is named by its ACP kind
   (`execute`, `read`, `edit`, ...), never by its title, which is a command
   line or a path.
2. **The errors.** Search `service:agent-harness-service
   @gen_ai.operation.name:execute_tool @gen_ai.tool.name:<tool> status:error`
   and read `error.message`. A tool reached through MCP has a second
   `execute_tool` span inside it with the downstream error.
3. **Recent deploys.** Compare against the latest `agent-harness-service`
   deploy and the service the tool calls.
4. **One session.** Take a failing span's `gen_ai.conversation.id` (the agent
   session id) to the `agent-session-analysis` skill to see what the model did
   around the failure.

`ExecuteCode` programs that fail are results, not errors, so they show in the
"Code-mode failure rate" widget, not here.

## Prompt cache breaks

Model calls missed the prompt cache because the request rewrote what the
session had already sent. Providers cache a request as a byte prefix (tools,
then system, then messages), so a mutation invalidates the cache from the
changed prefix position onward and bills everything after it at the uncached
price. The span metric covers ingested `chat_streaming` spans with reported
usage (`macro.genai.prompt_cache.outcome`); `derived_reason` names what
changed, and `changed_section` which system section.

**Rollout / activation condition:** Deploy cache-miss telemetry first so the
span metric and dashboard populate. The `agent-prompt-cache-breaks` monitor is
declared muted via `agent-prompt-cache-breaks-downtime` so an early stack
apply collects the baseline without triggering GoAlert Notify alerts (~10%
pre-fix break rate). Delete that downtime resource only after the known prefix
fixes deploy and the observed baseline drops below the 1% warning / 3% critical
thresholds. The first call after compaction currently counts as
`history_changed` until telemetry names compaction itself.

1. **Which change.** The "Cache misses by reason and changed section" widget.
   `tools_changed` is a tool added or reloaded mid-session; `system_changed`
   with a section is that section re-rendered between turns; `history_changed`
   is an earlier message replayed differently (reasoning, signatures, tool
   results) or the first call after compaction.
2. **Reproduce.** Add or un-ignore the case in
   `crates/ai/primitives/agent_loop/src/test/agent_loop/test_prompt_prefix.rs`;
   it names the first item that changed.
3. **Recent deploys.** A new `agent-harness-service` deploy that changes how
   requests are built is the usual cause. The rule is
   `.agents/rules/ai/prompt-cache.md`.
4. **One session.** Take a span's `gen_ai.conversation.id` to the
   `agent-session-analysis` skill.

## Subagent wake batching

Sibling completion wake batching activates automatically for every session
running with `subagent-orchestrator` enabled (across local, dev, and prod,
with no extra feature flag). Sessions without `subagent-orchestrator` never
delegate subagents and skip the sibling hold lock-free (`None`), keeping
Flag-OFF wake delivery unchanged.

The harness persists each child result as it becomes available. When the final
sibling settles (or a suppressed stop clears the last pending sibling), the
subagent service pushes an immediate `DrainNotifications` wake with no poll
wait or debounce. While an earlier sibling is still active, a fresh child-only
wake can wait up to ten seconds from the first stored result and arms a bounded
deadline wake timer at hold expiry, with `recover_notifications` as the durable
fallback. An explicit prompt, a mixed event batch, or recovery of an already
bound action can proceed earlier.

Pending sibling state is process-local, so a restart can release an existing
outbox entry before its siblings finish. A write admitted before a competing
stop can complete after a transport timeout. The stored notification identity
is reused on retry.
