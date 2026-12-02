# Macro computer setup traces

Use this to find where the time goes between Buy computer (or adding an agent
teammate) and the computer being Ready, and for an agent teammate, until the
agent is online.

## What one trace contains

The purchase request is the root (for an agent teammate, the web app's
`team-agent.add`). Every later step joins it during the first start, which for
an agent teammate lasts until the agent reports online ([Macro computers: Observability](../architecture/macro-computers.md#observability)):

| Span | Service | Meaning |
| --- | --- | --- |
| `team-agent.add` → `team-agent.invite`, `team-agent.add.wait_online` | web app | Click until the dialog's wait ended. `add.outcome` is `online`, `slow` (the wait timed out), `failed`, `gone`, a refusal (`declined`, `no_room`, `refused` with `add.refusal`) or `disposed`: the dialog went away (closed, navigated, remounted) during `add.disposed_during` (`request` or `wait`), so the result was never shown (`add.observed=false`). The wait records `wait.polls`, `wait.ended` (`settled`, `timeout`, `stopped`) and the last `wait.agent_status`. `add.buy_again=true` marks Add (or the notice's Try again) buying a computer again for an agent kept after a declined card, through `team_agents.buy_computer` instead of an invite. |
| `team_agents.create` | authentication_service | The invite request. `outcome` is `created`, `repeated` (a retry with the same purchase key), or the refusal's kind (`no_room`, `computer_unavailable`, ...; an agent's card is charged after the answer, so `payment_declined` shows only on a repeat of a declined invite). Children: `team_agents.ensure_enabled`, `require_purchase_rollout`, `create_account`, `team_agents.membership.add_agent`, then `team_agents.invite.undo` after a failure. |
| `team_agents.buy_computer` | authentication_service | Buying a computer again for an agent kept after a declined card (`POST /team_agents/{agent}/computer`), with `agent_user_id` and, once bought, `computer_id`. A refusal is the span's error: `has_computer` (the agent isn't `payment_declined`), `no_room`, or `purchase_confirming`. Its child `team_agents.invite.purchase` → `reserve` is the purchase, charged later by the billing worker as an invite's is. |
| `team_agents.invite.repo_seed` → `team_agents.repo.seed` | authentication_service | The invite's head start on the agent's repository, run beside the team join and purchase through agent_git's `ensure_repo` (`POST /internal/repos/ensure`), which creates a missing repo and never rotates a live token; a failure, including the token mismatch of a repo enrollment already made, is `outcome=error` and leaves the work to enrollment's `team_agents.repo.create`. Below `agent_git.create_repo` (enrollment) are `agent_git.lock_repo`, `find_repo`, `agent_git.repo.create` and `upsert_repo`; `agent_git.repo.create` has `created` and one child per step, `agent_git.repo.staging`, `.init`, `.template` (with `agent_git.repo.write_files`, `files`, `bytes`), `.publish` and `.cleanup`, and every git subprocess is an `agent_git.git` with `git.command` (`init`, `add`, `commit`). |
| `team_agents.invite.purchase` → `reserve` | authentication_service | Purchase; `reserve` holds the persisted parent. |
| `computer.purchase.invite_phase` | authentication_service | Teammate purchases add `phase=price` for paid price resolution and `phase=commit` for the Postgres commit after the computer row and outbox effects are staged. |
| `computer.purchase.charge` | authentication_service | The purchase's subscription update, run while the guest is created; `outcome` is `charged`, `refused` or `unknown`. An agent teammate's purchase has none: its charge is the billing worker's `computer.billing.charge`, after the invite answered. |
| `computer.setup.payment` | authentication_service | Reservation until the charge settled or the comp; overlaps `computer.setup.create`. |
| `computer.billing.effect` → `computer.billing.charge` / `computer.billing.settle_charge` | authentication_service | Every agent teammate's charge (woken as the invite answers; `outcome` `charged` or `refused`), delayed payment recovery when a request did not settle its charge, and the fence of a computer released while charging. |
| `computer.agents.effect` → `team_agents.hold_declined` | authentication_service | The agent effect after a refused charge released the agent's computer (a failed first start runs `undo_invite` there instead): revokes the agent's API key and voids its repo token, keeping its account, seat, DM, mailbox and repo. `outcome` is `held`, `moved_on` (the agent is on a new computer already; nothing revoked) or `gone` (no agent in that team). |
| `computer.setup.create` | agent_harness_service | Conversion until the guest boots: outbox wait, fleet create, capacity wait (`capacity_waited`). |
| `computer.fleet.work` → `firecracker_fleet.create` / `docker_fleet.create` → `computer.enrollment.issue` | agent_harness_service | The fleet create effect itself. |
| `computer.setup.boot` | agent_harness_service | Guest boot until macrod first connects (boot, `macrod enroll`, harness claim, connect). |
| `claim_pairing` | document_storage_service | macrod claiming its harness (its request carries the setup `traceparent`). |
| `computer.macrod.connected` | agent_harness_service | The first connection being recorded. |
| `computer.setup` | agent_harness_service | Total, reservation until macrod first connected. |
| `run_enroll`, `macrod.enroll.claim` | macrod | Guest-side detail, exported to the enrollment's telemetry intake (`Deployment.telemetry_url`). |
| `computer.setup.agent_handoff` | agent_harness_service | Agent teammate: macrod connected until macrod took the agent (the queued hand-off ran; it does not wait for the charge). |
| `computer.agent.deliver` → `computers.agent_enrollment.issue` | agent_harness_service, authentication_service | The hand-off: the agent's environment issued and sent down macrod's socket. |
| `macrod.agent.apply` | macrod | macrod staging the environment (and the setup `traceparent`) for the guest. |
| `computer.setup.agent_start` | agent_harness_service | Hand-off until the agent reports online: guest install, `start-agent` (clone, lock check), the runtime's start. Missing if the agent came online before its hand-off was recorded as finished. |
| `agent.start` → `agent.launch` → `agent.launch.*` | macro-agent | `start-agent`'s steps (`settings`, `clone` on a first start, `configure`, `rollback`, `packages`, `compatibility` (the muppet API check)) until it execs the runtime; the script times them and the runtime exports them. |
| `agent.start` → `agent.start.*`, `agent.online.report` | macro-agent | The agent's start, from `start-agent`'s start (its own process start without one), and its online report (`team_agents.agent_online` joins). |

The control-plane wait spans are exported with their recorded start and end
times when the next milestone arrives, so a still-running wait is not visible
yet: look at the last finished one and the computer's current phase.

## Find a setup trace

In Tempo (local Grafana at http://localhost:3001, datasource `tempo`):

```traceql
{ name = "computer.setup" && span.computer_id = "<computer uuid>" }
```

Slow setups across computers:

```traceql
{ name = "computer.setup" && duration > 5m }
```

Open the trace; the wait spans show which phase took the time. To see setups
still in progress, search any phase: `{ name =~ "computer.setup.*" &&
span.computer_id = "<computer uuid>" }`.

In Datadog, use `operation_name:computer.setup @computer_id:<computer uuid>`,
and the `computer.setup.phase.duration` / `computer.setup.duration`
histograms (by `phase`) for distributions.

For teammate invites, read the seed, price, reserve, billing lock, conversion
and charge spans on the request trace when the purchase settles there. If the
confirmation worker converts the reservation later, find the commit span
under its recovery trace using the computer ID on the conversion parent.
The commit phase measures the Postgres commit call and its acknowledgment.
An error leaves the commit outcome uncertain. A retry that finds an existing
computer does not emit another insert commit. The computer row's `created_at`
is copied from the reservation and marks an earlier point.

## Rate limit at the intake

Deployed computers export through the analytics proxy
(`services/analytics-proxy`), which rate-limits by client IP (300 requests /
10 s). Computers behind one egress IP share that budget. macrod and the agent
already send `x-macro-computer-id`, but the proxy ignores it: the header is
unauthenticated, so honouring it would let any client raise its own limit.
A per-computer limit waits on a signed id. A 429 there drops spans: look for
missing guest spans across many computers of one host.

## Local collector

`just run_local` starts the shared LGTM collector (`macro-lgtm-1`) and attaches
it to the instance's `services` network as `otel-collector`. A stack started
without it logs `BatchSpanProcessor.ExportError` DNS errors. Attach the running
collector to that stack without restarting it:

```sh
docker network connect --alias otel-collector macro-<instance>_services macro-lgtm-1
```

If no collector runs yet, start it first with
`docker compose --project-directory . -f docker/docker-compose.yml --profile lgtm up -d lgtm`
from the repository root.
