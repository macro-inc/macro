# teammate_issue_reports

## What it is

Part of agent teammates: problems a teammate reports about Macro (a service
erroring, empty or garbled data, a missing capability, a refusal, or a site
outside Macro blocking it), posted by the "Teammate Reports" system bot
(`bot_id::TEAMMATE_REPORTS_BOT_ID`) into the engineers' channel of the
environment the harness runs in.

## How it works

The runtime (`packages/teammate/behavior/capabilities/issues`) sends a report
→ `IssueReport::validated` trims, bounds and masks it (`secret_masking`) →
`IssueReportRepo::file` puts it in its problem's thread (fingerprint:
teammate, category, capability; `DEDUPE_WINDOW` a day) or opens one under
the rate limits → `IssueReports` posts a new thread's root, and a repeat as
a reply only at 2, 4, 8, … reports.

## Start here

- `src/domain/models.rs`: categories, limits, the report and its fingerprint.
- `src/domain/service.rs`: what gets posted when.
- `src/domain/message.rs`: what engineers read.
- `src/target.rs`: the channel per environment.

## Scope

- Owns: `teammate_issue_report` (one row per thread, facts only: never a
  report's text, which is only in the posted message).
- Not here: the route and the channel adapter →
  `services/agent_harness_service/src/teammates/issue_reports.rs`
  (`POST /brain/teammate/issue-reports`, teammate key).

## Checks

- `cargo test -p teammate_issue_reports --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- The channel is a typed constant per environment (`ReportTarget`), never
  Doppler and never the caller's choice; `OVERRIDE_TEAMMATE_REPORT_CHANNEL`
  points a local stack at its own channel. An environment without one
  files and traces reports but posts nothing (`recorded`). Dev has none yet.
- Posting is idempotent by message id: a thread's root is its first
  report's id, a reply the repeating report's (`post_from_event`), so a
  retry with the same id never posts twice, and a root whose post failed is
  posted by the problem's next report.
- The bot posts with a channel-scoped receipt minted in the adapter (system
  bots have no `bots` row and no membership); posts are `Unprompted`, so
  they trigger no agent.
- Never put a report's text in spans or logs: ids, category, counts only.

## Related

- Rules: `.agents/rules/secret-masking.md`, `.agents/rules/config-and-service-urls.md`
