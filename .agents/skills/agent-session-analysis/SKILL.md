---
name: agent-session-analysis
description: >-
  Find out why agent sessions are slow, expensive, or wrong. Use when asked to
  look at a specific agent session, export sessions for analysis, compare
  models on real sessions, or fan out agents over many sessions to rank what
  makes them slow or fail.
allowed-tools: Bash, Read, Grep, Glob, Agent
---

# Agent session analysis

Two sources, used together:

- **The session log** (`agent_session_log`): every ACP frame, so every prompt,
  thought, tool call, result and answer. Read it with
  `tooling/agent_session_view` (see its `AGENTS.md`). Times are when each
  frame was appended, read from its UUIDv7 id.
- **Traces** (Datadog us5, `service:agent-harness-service`, a session's
  `execute_tool` and `invoke_agent` spans by `@gen_ai.conversation.id:<id>`):
  true tool durations and result sizes on `execute_tool`, per model call sizes
  and cache tokens on `chat_streaming` (same traces), per turn counts on
  `agent.acp.prompt` and `agent.turn`. The fields are listed in
  `crates/ai/sessions/agent_session/README.md`. Spans are sampled and kept 15 days; a
  missing span proves nothing. `--datadog` merges them into the viewer.
  An agent teammate's own wakes, scripts, browser steps and CAPTCHA solves
  are `service:macro-agent`, named by `resource_name`: start from
  `@agent.wake_id:<id>` or `@computer_id:<uuid>` (packages/teammate
  `ARCHITECTURE.md`, "Traces").
- **Per-call cache misses** (`ai_usage_observation`, one row per provider
  attempt, never sampled): `prompt_cache_outcome`, the provider's
  `prompt_cache_provider_reason`, Macro's `prompt_cache_derived_reason` (what
  changed since the session's previous call; `unexplained` means no
  request-side change was detected, e.g. provider routing, eviction, or TTL)
  and `service_tier`. On `chat`/`chat_streaming` spans, the cache fields are
  `macro.genai.prompt_cache.*` and `service_tier` is
  `macro.genai.response.service_tier`.

## One session

```sh
tooling/agent_session_view/agent-session-view <session-id>             # HTML timeline (prod replica)
tooling/agent_session_view/agent-session-view <session-id> --markdown  # <id>.md + <id>.full.md
tooling/agent_session_view/agent-session-view <session-id> --datadog   # + span timings, model-call lane
tooling/agent_session_view/agent-session-view <session-id> --serve 8000 # serve it on 127.0.0.1:8000
```

`--serve` is unauthenticated, binds to loopback and answers only that one
page.

To share a rendered page over HTTPS on the tailnet only (not the LAN):

```sh
mkdir /tmp/asv-share && cp ~/.cache/agent-session-view/<id>.html /tmp/asv-share/  # that file alone
python3 -m http.server <p> --bind 127.0.0.1 --directory /tmp/asv-share
sudo tailscale serve --bg --https=<P> http://127.0.0.1:<p>
# open https://<machine>.<tailnet>.ts.net:<P>/<id>.html; when done:
sudo tailscale serve --https=<P> off
```

`--serve <p>` does the first two steps and prints the `tailscale serve`
lines. The page has no auth and holds user content: tailnet only, never
`tailscale funnel`, and take it down when done.

Add `--env dev` for dev. Read the `.md` first: the header says where the
time went and lists the slowest gaps and failures; each turn has a step table
(offset, gap before the step, kind, tool, result size, status, first error
line). The `.full.md` has the uncut code and results under the same step
numbers. Gaps are model time plus anything not recorded as a step; with
`--datadog`, tool steps run from their span's start to its end and each turn
lists its model calls (first chunk, tokens, cache reads, largest prompt
parts) and its context: the SDK docs Jev selected (`selected:0` means the
prompt held only the entity catalog), the eager, loaded and deferred tools,
and flags. Read the header's Flags first: `no-sdk-index` with
`guessed-sdk-methods` is the `invented-api` pattern with its cause.

To read what the model actually read, add `--reconstruct`: each turn's
`<macro_sdk>` docs, preamble and Macro prompt are rebuilt from source at the
commit that served it and checked against the span's bytes and hash. The
viewer shows each part's text and its status: verified, mismatch (the
rebuilt text differs from what the span recorded), unverified (built from
inputs the tool had to infer, or nothing to check against), or not
reconstructed (per-user or private parts such as memory); the `.full.md`
has the texts. The first run at a commit builds Rust, so expect a wait.

## Many sessions

```sh
tooling/agent_session_view/agent-session-view --query --since 2026-10-19 \
  --model gemini --min-tools 15 --limit 40 --out ~/.cache/agent-session-view/batch-gemini
```

Filters: `--since/--until` (created), `--owner` (`owner_id`), `--model`
(substring), `--include-routines`, `--min-seconds` (first to last frame),
`--min-tools`. One tunnel serves the whole batch; it writes each session's
markdown plus `index.md`. Exports are user content: keep them out of the repo.

## Fan out over the corpus

1. Export a batch as above. Read `index.md` and drop sessions too short to say
   anything.
2. Start one Sonnet subagent per 3 to 5 sessions, in parallel, each given its
   files and this rubric. Ask for findings as `pattern | session | turn.step |
   seconds or bytes lost | one line of evidence`, nothing else.
3. Merge the rows: group by pattern, sum the time lost, count sessions, and
   rank causes by total time lost, then by sessions affected. Keep two or
   three evidence lines per cause and the session ids.

Rubric (patterns found so far; report others under `other: <name>`):

- `doc-dump`: tool search or documentation results of 60 KB or more
- `invented-api`: SDK methods or arguments that do not exist
- `subagent-without-tools`: a Subagent call that could not act
- `list-without-activity`: lists returned without the activity metadata the
  task needed
- `overclaim`: the answer states more than the tool results support
- `huge-result`: a raw tool result large enough to crowd the context
- `serial-calls`: independent calls made one at a time
- `repeated-failure`: the same failing call repeated
- `silent-cap`: SDK results cut at 100 channels or 5 messages without saying so
- `search-error`: search 500s, or agent sessions polluting search results
- `missing-capability`: something the user needed that no tool offers (custom
  MCP connect, PDF attachments, the CRM interaction timeline, ...)
- `slow-model-round`: a single model gap over 15 s, with what preceded it
