---
pr: 12422
title: "fix(macrod): explain a Codex sandbox policy refusal instead of \"Internal error\""
date: 2026-12-02
area: "macrod"
crates:
  - "agent_fold"
  - "agent_runtime_protocol"
  - "coding_agent_worker"
  - "folds"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-agent-fold/generated/types.ts"
  - "crates/agent_runtime_protocol/src/domain/turn.rs"
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/src/codex_policy.rs"
  - "crates/coding_agent_worker/src/codex_policy/test.rs"
  - "crates/coding_agent_worker/src/harness.rs"
  - "crates/coding_agent_worker/src/harness/test.rs"
  - "crates/coding_agent_worker/src/main.rs"
  - "crates/folds/agent_fold/src/domain/test/fold.rs"
  - "packages/sdk/generated/agent-fold/index.ts"
severity: user-facing
source: backfilled
---

# fix(macrod): explain a Codex sandbox policy refusal instead of "Internal error"

[#12422](https://github.com/macro-inc/macro/pull/12422), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

When an administrator limits the sandbox modes Codex may use on a machine (Codex's managed requirements, `allowed_sandbox_modes`), codex-acp still opens every session in its default "Approve for me" mode, which runs a workspace-write sandbox, and still advertises modes the policy forbids. Codex then refuses every prompt before any model call. codex-acp relays that as a bare JSON-RPC `-32603 Internal error`, so an owner-hosted macrod session showed only "Internal error"; the actual cause was in `error.data.details`, together with the policy file's path on the operator's machine.

## Fix

- `crates/coding_agent_worker/src/codex_policy.rs`: recognizes exactly one shape on the agent → service path: code `-32603` whose `data.details` is Codex's constraint error ``invalid value for `sandbox_mode`: `<Mode>` is not in the allowed set [<Mode>, …] (set by …)`` (optionally behind a context prefix), with every mode name parsed into a typed `CodexSandboxMode`; the file-read denial check's fixed `[read-only, workspace-write]` is recognized as its own restriction, since it is not the administrator's allowed set. Unknown mode names, other fields, other codes, other locations, malformed lists: passed through unchanged.
- The bridge (`harness.rs`) rewrites a recognized refusal before it leaves the machine: same code, message `Codex's sandbox policy on this machine does not allow <mode>`, and `data` becomes a `FailureNotice` of the new kind `sandbox_mode_not_allowed`. For a refused confined mode (read-only, workspace-write) it leads with "Ask whoever manages this machine's Codex policy to allow <mode>"; for a refused unconfined mode (danger-full-access, external-sandbox) it never asks to loosen the policy and says to start the agent in a mode the policy allows. A file-read denial says the policy restricts which files Codex may read and to start the agent in a mode the policy allows, without listing an allowed set. The allowed-modes notices list the allowed modes neutrally and says trying again fails until the mode or policy changes. If the rewritten message cannot be re-encoded, the original error is forwarded unchanged (today's behavior) and the failure is logged locally. The fold and the existing `FailureNoticeCard` render it in place of "Internal error". This refusal's raw details and the path never reach the service, the session log, telemetry or spans (other Codex output, e.g. config warnings relayed as message chunks, is out of scope); macrod logs only the typed modes locally.
- Nothing is cached: each answer is judged on its own, so a policy change between sessions or resumes applies on the next prompt. Launch and resume frames are untouched, and macrod never picks a mode (in particular never Full access).
- `FailureNoticeKind::SandboxModeNotAllowed` in `agent_runtime_protocol`, with regenerated web and SDK fold types. An older server or web reads an unknown kind as no notice and shows the new message text.

Tests: unit tests for the parser and rewrite (policy allowed set and file-read denial, rejected near-misses, refused confined vs unconfined modes, empty allowed set, every non-policy message unchanged; assertions on kind, modes and absence of the details rather than full wording); a bridge test through the real `bridge()` with a fixture ACP agent (python) that refuses under a synthetic policy file and records model calls: launch passes `modes` through, the first prompt and a retry on the same session get the notice, no model call is recorded, a non-policy `-32603` keeps its shape, and after the policy changes a new session's prompt reac

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/12422)._

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
