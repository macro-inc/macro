# Agent teammates and Passwords: production launch checklist

The order to launch one staff agent teammate on production, with Passwords,
and then widen. Each row says who runs it, the command or where it lives, the
check that must hold before the next row, and how to undo it. Commands and
full checks live in the detailed runbooks; this page only orders them:

- [Agent teammates on production](agent-teammates-prod.md) (cited as **ATP §n**)
- [Firecracker rollout](firecracker-computers-rollout.md)
- [Host provisioning](../guides/firecracker-host-provisioning.md)
- [Teammates control plane design](../design/teammates-control-plane.md)

## Rules

- **Approval** marks a step that changes production or repository settings: a
  deploy, a Pulumi stack, a NixOS install, a Doppler write, a database write, a
  flag, OpenBao init, a Kafka topic, a GitHub environment. The driver stages it
  completely (exact command or PR, risk, rollback) and runs it only after
  the approver's go for that step. A go for dev never covers production.
- Everything else (PRs, rebases, CI, dev proofs) the driver does without
  asking.
- Never print a production secret. Read production Doppler by name only.
- Billing is not a gate: computers are free (#13107) and stay behind
  `enable-macro-computers`. The usage ledger (#12930, #12937) lands on its own.

## Owners

| Owner | Lane |
| --- | --- |
| Driver | The teammates launch (this page), MACRO-7499..7504 |
| Passwords PM | Passwords cards and the `macro.password_vault` topic |
| OpenBao worker | Production OpenBao and its three PRs (#12987, #11013, #12558) |
| Control plane workers | The `/internal/admin` endpoint and its areas (#13858) |
| Approver | Every step that needs approval |

## A. Code on `main` and in a production release

| # | Step | Owner | Command or where | Check | Rollback | Approval |
| --- | --- | --- | --- | --- | --- | --- |
| A1 | `TEAMMATES_OPERATOR_KEY` in Doppler `agent-harness-service` `dev` and `prd`; the rollout workflows read it there with `DOPPLER_TOKEN`, and refuse a prod dispatch not from `main` or not by a repository admin or maintainer | Repo admin | Doppler | `doppler secrets get TEAMMATES_OPERATOR_KEY --project agent-harness-service --config prd --plain >/dev/null` succeeds | rotate the key in Doppler and redeploy the harness | Yes |
| A2 | Merge #13418: the image upgrade pass in every environment, and an upgrade with no computers (stage only) | Driver | `can-merge` | CI gate green on its head; merged | revert the PR | No |
| A3 | Host configuration PR: `controlPlaneSources` in `Pulumi.prod.yaml`, `nix/hosts/_nixos/firecracker-prod-1.nix`, its `nixosConfigurations` entry, the production client certificate (public half) | Driver | ATP §1.1–1.3 | `nix eval .#nixosConfigurations.firecracker-prod-1.config.networking.hostName` prints `"firecracker-prod-1"`; CI green | revert the PR | No (making the certificate is local; its key goes to Doppler in C1) |
| A4 | Production release containing #13270, #13273 (in `v2026.12.3.2`) and #13418 | Approver | the normal release; `git merge-base --is-ancestor <commit> <tag>` | ATP §0.1 prints `contained` for each | redeploy the previous tag | Yes |
| A5 | Control plane (#13858 and its area PRs) | Control plane workers | — | merged | revert | No |
| A6 | **Blocking.** The first production release containing #12888 (the host API becomes gRPC only) is a coordinated cutover: deploy `agent-harness-service`, then at once `nixos-rebuild` `firecracker-prod-1` to the gRPC host agent built from the same commit. Between the two the harness cannot reach the host | Driver | release as in A4; then, over an IAP tunnel (`gcloud compute start-iap-tunnel firecracker-prod-1 22 --local-host-port=localhost:22222 --zone us-east4-a`): `NIX_SSHOPTS="-p 22222" nixos-rebuild switch --flake .#firecracker-prod-1 --target-host <OS Login user>@localhost --sudo`, from the release's commit | on the host, `firecracker-host client --endpoint <endpoint file> health` answers over gRPC; the harness logs no `computer host unavailable` for the host, and its row's capacity report is under 2 minutes old (ATP §2) | roll back both together: the harness to the previous tag (per-service workflow) and the host with `nixos-rebuild` from that tag's commit; never one without the other | Yes (release and host) |

A6 blocks the release that first carries #12888: an old harness cannot reach
a gRPC host and a new harness cannot reach an old one, so the host is
rebuilt from the release's commit right after the harness deploys. Plan the
window: computers on the host can't be created, woken or reached until both
are done.

#13974 is ordered at C9b, not here: deployed before production has a staged,
desired image for each family, every create fails.

A5 is not a gate. Until it merges, hosts are registered and opened with the
hand SQL in ATP §2 and §4; once its `Hosts` area runs on production behind
its own operator key, use `teammates_admin hosts` instead and drop the SQL
from ATP.

## B. Passwords on production (OpenBao)

Run by the OpenBao worker from its own checklist; tracked here because the
smoke test (E5) needs it. Step numbers are that checklist's.

| # | Step | Owner | Check | Rollback | Approval |
| --- | --- | --- | --- | --- | --- |
| B1 | GitHub environments `openbao-dev` and `openbao-prod` (1), which every OpenBao deploy waits on; AWS bootstrap script as the admin IAM user (2); optional scoped Pulumi token (4) | Repo and AWS admin | environments listed; script prints each verification | per-step rollback files the script writes | Yes |
| B2 | Dev deploy, init, cutover with #11013 merged (5–7) | OpenBao worker | dev Passwords saves and reads a credential | redeploy previous DSS; re-run bootstrap with the RS256 key | Yes (deploy, init) |
| B3 | Merge #12987 (prod stack), re-add prod to the workflow, `pulumi up` (9) | OpenBao worker | 3 nodes healthy | volumes are `protect`ed; re-run `up` | Yes |
| B4 | Prod init: 5 PGP recovery shares, threshold 3, root token revoked (10) | OpenBao worker, approver present | `bao status` initialized, unsealed | none (init is one-way); the approver names the share holders first | Yes |
| B5 | Doppler `cloud-storage-service/prd`: `OPENBAO_ADDRESS`, `PASSWORDS_JWT_ISSUER`, `PASSWORDS_JWT_KMS_KEY_ID` (11) | OpenBao worker | listed by name | delete the keys | Yes |
| B6 | Rebase and merge #12558 (vault config required) **last**, then a production release (13) | OpenBao worker | DSS boots on prod; no Passwords 503 | revert, redeploy | Yes (release) |
| B7 | `macro.password_vault` topic: dispatch **Deploy Service (Generic)** for `kafka-cluster`, dev then prod, before B6's release | Passwords PM | topic listed on the prod cluster | none needed (an unused topic is harmless) | Yes |
| B8 | `enable-passwords-v1` for the approver, then staff (15); smoke test and DR drill (14) | OpenBao worker | the approver saves and reads a credential on prod | flag off | Yes |

B7 is not a gate: without the topic Passwords works, only live updates are
missing. Run it before staff use Passwords.

## C. The production host and fleet

| # | Step | Owner | Command or where | Check | Rollback | Approval |
| --- | --- | --- | --- | --- | --- | --- |
| C1 | Read-only survey | Driver | ATP §0.2–0.6 | you know the missing keys, host rows, flag targeting | — | No |
| C2 | Create the host: `pulumi up --stack prod` in `infra/stacks/firecracker-host` | Driver | ATP §1.4 (preview first, posted with the go/no-go) | preview creates only the listed resources; outputs `externalAddress`, `internalAddress` | instance has deletion protection: turn it off, `pulumi destroy`; the durable disk is `protect`ed and kept | Yes |
| C3 | Install NixOS with nixos-anywhere | Driver | ATP §1.5 | services active; no ZFS refusal in the journal; in Datadog, `firecracker_host.ready{env:prod}` and `firecracker_host.storage.used{env:prod}` have data for `host:firecracker-prod-1` within 10 minutes (else every Firecracker monitor is blind) | reinstall (formats the disk: only while it holds no computers) | Yes |
| C4 | Register the host, `admitting = false` | Driver | ATP §2 (SQL on the primary, or `teammates_admin --env prod hosts register` after A5) | row exists, `admitting` false | `DELETE` the row while it holds no computers | Yes |
| C5 | Harness Doppler `agent-harness-service/prd`: `COMPUTERS_FLEET`, `COMPUTERS_CONTROL_PLANE_ID`, `COMPUTERS_IMAGE`, `COMPUTERS_AGENT_IMAGE`, `COMPUTERS_FIRECRACKER_CLIENT_CERT`, `COMPUTERS_FIRECRACKER_CLIENT_KEY`; never `COMPUTERS_ROLLOUT_ALLOWLIST` | Driver | ATP §3.1 | six names listed, no allowlist | delete `COMPUTERS_FLEET` and redeploy | Yes |
| C6 | `authentication-service/prd`: `COMPUTERS_AGENT_EFFECTS=true` | Driver | ATP §3.2 | name listed | set `false`, redeploy | Yes |
| C7 | Redeploy both services on the release tag | Driver | ATP §3.3 | one deployment each; host row reports capacity within 2 min (ATP §2 Verify) | redeploy after reverting C5/C6 | Yes |
| C8 | Open the host (`admitting = true`); the flag still blocks purchases | Driver | ATP §4.2 | row `admitting` true | set it false | Yes |
| C9 | Image rollout to prod with no computers: the dev-proven version and commit | Driver | ATP §4.1, §4.3 (`environment=prod`, dispatched from `main` by the approver, a repository admin or maintainer) | `image and its goldens ready on every host`; `image_missing` 0 | roll back to the previous image (ATP §8.4) | Yes |
| C9a | Make the staged version both families' desired image (needs #13934 on production) | Driver | `doppler run --project agent-harness-service --config prd -- cargo run -p teammates_admin -- --env prod images releases`, then `... images set-desired agent <version>` and `... images set-desired regular <version>` | `images releases` shows the version staged and desired for both families | `images set-desired` back to the previous version | Yes |
| C9b | Merge #13974 (new computers boot their family's desired image; the harness stops reading `COMPUTERS_IMAGE`), then a production release | Driver | `can-merge` only after C9a holds; release as in A4 | a staff create (E4) boots the desired image | revert and redeploy; keep `COMPUTERS_IMAGE` and `COMPUTERS_AGENT_IMAGE` in `prd` until no rollback target reads them | Yes (release) |
| C10 | Production monitors exist (`computers.ts`, `firecracker.ts`, `computer-capacity.ts`) | Driver | ATP §7; apply `infra/stacks/monitoring` if missing | each `[PROD]` monitor found in Datadog | `pulumi up` of the previous commit | Yes (if an apply is needed) |
| C11 | Load the production residential IPs (the five reserved for production, never dev's) into the harness's browser proxy pool | Driver | `doppler run --project agent-harness-service --config prd -- cargo run -p teammates_admin -- --env prod proxies import <prod list> --country US`, then `... proxies status` ([teammates_admin](teammates-admin.md#proxies)); the list file stays on the operator's machine, one `host:port:username:password` per line | `status` counts 5 free proxies; output has counts only | the rows sit unused until a teammate leases one; removing them is a database write | Yes |
| C12 | The production runtime channel, major 5 (`packages/teammate` is 5.x; dev's default is `dev5` since 2026-12-06) | Driver | `doppler run --project agent-harness-service --config prd -- cargo run -p teammates_admin -- --env prod channels create prod5 --major 5 --follow-newest --default`, then `... channels list` and `... runtime desired` ([rollout](firecracker-computers-rollout.md#release-channels)) | `prod5 (major 5)` is the only default and its target is the newest 5.x release; `runtime desired` follows the newest 5.x. **No-go** for E4 if the default channel is not major 5 | `channels edit prod5 --default false` (nothing rolls with no default); a channel's major never changes, so a later major gets a new channel | Yes |

Without C11 a teammate's browser runs on the host's datacenter address
(event `direct`, reason `noResidentialIp`) instead of a residential one.

## D. Mail

| # | Step | Owner | Check | Rollback | Approval |
| --- | --- | --- | --- | --- | --- |
| D1 | Mailbox capacity for launch (MACRO-7460) | Approver decides | `teammates_admin --env prod mail list` shows room for the staff teammates | — | Yes |
| D2 | Mail margin (#12937) | Not a gate (billing) | — | — | No |

If D1 is not ready, the smoke test skips mail
(E5) and staff launch waits on it.

## E. Staff launch

| # | Step | Owner | Command or where | Check | Rollback | Approval |
| --- | --- | --- | --- | --- | --- | --- |
| E1 | `enable-agent-teammates` covers staff (should already) | Driver | PostHog, read only | staff condition present | — | No |
| E2 | `enable-macro-computers`: a staff-only release condition, 0 % otherwise | Driver | ATP §5 | a staff admin sees **Invite Agent**; a non-staff account doesn't see Computers | remove the condition | Yes |
| E3 | Staff team on a paid plan that is not trialing | Driver | ATP §5 | team's plan read | — | No |
| E4 | Create one teammate as a staff admin | Driver | ATP §6 | setup milestones in order; hello DM within about 20 s of online | remove the teammate (ATP §8.2) | No (behind the flag) |
| E5 | Smoke checks: DM reply, browse, mail, Passwords, take over and hand back, remove | Driver | ATP §6 1–6, plus the dev QA list the teammates QA worker runs | every check passes, or its skip is recorded with the reason | ATP §8 | No |
| E6 | Report MACRO-7503 done with the trace links | Driver | — | — | — | No |

## F. Widen (MACRO-7504)

The approver's decision. Widening is a flag change only (`enable-macro-computers`
audience) once capacity holds: watch sold units per host (alert at 85 %,
[capacity](computer-capacity.md)) and add hosts with C2–C9 before it.

## Rollback order

Flag off (E2) first; then remove test teammates; then close the host (C8);
then a bad image (C9); then detach the fleet (C5). ATP §8 has the commands.
Never delete a host's durable disk or pool.
