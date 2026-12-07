# Docs

| Directory | Contents |
| --- | --- |
| [`development/`](development/) | How to build, run, test, and style code in this repository. |
| [`guides/`](guides/) | End-to-end walkthroughs: adding a service, entity, block, and more. |
| [`architecture/`](architecture/) | How shipped systems work today. |
| [`design/`](design/) | Proposals, plans, and audits; check each doc's status. |
| [`runbooks/`](runbooks/) | Rollouts, migrations, imports, demos, and the response steps that prod alerts link to. |
| [`agent-guide/`](agent-guide/) | How browser agents operate the app, not how to develop it. |

Docs that belong to one app, service, or crate live next to its code.

External chats: [architecture](architecture/external-chats.md), its WhatsApp
provider ([linked devices](architecture/whatsapp-linked-devices.md)) and the
[External view walkthrough](agent-guide/external.md).

Document sync: [DSS sync router](architecture/sync-router.md).

Email: [frontend architecture](architecture/email.md) and
[backend composition and boundaries](architecture/email-backend.md), including
the [private IMAP/SMTP engine](architecture/imap-engine.md) and its [port coverage](design/imap-smtp-port-ledger.md).

Public events (webhooks, live streams, SDK): [event streams](architecture/event-streams.md)
and the [access model](../crates/platform/events/event_access/ACCESS_MODEL.md).

Billing: the [Stripe event inbox](architecture/stripe-event-inbox.md).

Connector service: the [threat model](architecture/connector-threat-model.md) and
runbooks for [mass revocation](runbooks/connector-mass-revocation.md), the
[KMS grant cut](runbooks/connector-kms-grant-cut.md), the
[token-key cut](runbooks/connector-token-key-cut.md),
[rollback](runbooks/connector-rollback.md), [restore](runbooks/connector-restore.md)
and [a vendor down](runbooks/connector-vendor-down.md).

Macro computers: [architecture](architecture/macro-computers.md), the
[setup trace runbook](runbooks/computer-setup-traces.md), the
[Firecracker security model](architecture/firecracker-computers-security.md), the
[teammate Home Manager](architecture/teammate-home-manager.md), the
[Firecracker rollout](runbooks/firecracker-computers-rollout.md), and
[agent teammates on production](runbooks/agent-teammates-prod.md) with its
[launch checklist](runbooks/teammates-prod-launch.md), and the
[`teammates_admin` operator guide](runbooks/teammates-admin.md).

Contacts: [disk-backed directory implementation plan](design/disk-backed-contacts.md),
[approved name-focused search design](design/contact-name-search-proposal.md) (implementation in progress).

Local cache fill: [streamed cache sync](architecture/streamed-cache-sync.md).

Agent guidance per SDK area: [`@routing` and `@agent`](architecture/agent-sdk-guidance.md).

MCP servers: [public MCP and the ChatGPT server](architecture/mcp-surfaces.md).

Observability: [Grafana for Datadog users](guides/grafana-for-datadog-users.md)
(service pages, traces, logs and queries in Grafana).

Bots: [building a bot](guides/bots.md) (set one up in the app, then search and
post from the TypeScript SDK).

Agent session activity: [correlation and visibility](architecture/agent-activity-correlation.md).

Agent teammates control plane: [one typed admin endpoint and reconcilers](design/teammates-control-plane.md) (proposed).

Agent screens: [watch and take over an agent teammate's desktop](design/agent-screen.md).

CAPTCHA vision lab: [Kimi vision smoke test on loopback challenge families](design/kimi-vision-captcha-lab.md) (lab only).

CRM: [selective email contribution design](design/crm-selective-email-contribution.md).
