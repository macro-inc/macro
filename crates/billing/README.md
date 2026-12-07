# crates/billing

## What it is

Billing: AI usage metering and quota admission (`ai_usage`, `ai_billing`, which talks to Stripe), the ledger for metered use that is not a model call (`usage_ledger`), the Stripe event inbox, and referrals.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`ai_admission`](ai_admission/AGENTS.md) | AI billing: the admission port (`AiAdmissionService`) that gates user-owned AI work, its public errors (`AiAdmissionError`, `DenyReason`) and their HTTP contract. |
| [`ai_billing`](ai_billing/AGENTS.md) | AI billing family; [core](ai_billing/core/AGENTS.md), [inbound](ai_billing/inbound/AGENTS.md), [outbound](ai_billing/outbound/AGENTS.md). |
| [`ai_billing/core`](ai_billing/core/AGENTS.md) (package `ai_billing_core`) | Part of `ai_billing`: the domain: models, ports and services. No I/O. |
| [`ai_billing/inbound`](ai_billing/inbound/AGENTS.md) (package `ai_billing_inbound`) | Part of `ai_billing`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`ai_billing/outbound`](ai_billing/outbound/AGENTS.md) (package `ai_billing_outbound`) | Part of `ai_billing`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`ai_usage`](ai_usage/AGENTS.md) | AI usage family; [core](ai_usage/core/AGENTS.md), [inbound](ai_usage/inbound/AGENTS.md), [outbound](ai_usage/outbound/AGENTS.md). |
| [`ai_usage/core`](ai_usage/core/AGENTS.md) (package `ai_usage_core`) | Part of `ai_usage`: the domain: models, ports and services. No I/O. |
| [`ai_usage/inbound`](ai_usage/inbound/AGENTS.md) (package `ai_usage_inbound`) | Part of `ai_usage`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`ai_usage/outbound`](ai_usage/outbound/AGENTS.md) (package `ai_usage_outbound`) | Part of `ai_usage`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`metering_core`](metering_core/AGENTS.md) | Pure metering decisions shared by AI callers: admission, call accounting and meters over ai_billing and ai_usage. |
| [`referral`](referral/) | Part of the billing feature (referrals). |
| [`referral/core`](referral/core/) (package `referral_core`) | Part of `referral`: the domain: models, ports and services. No I/O. |
| [`referral/inbound`](referral/inbound/) (package `referral_inbound`) | Part of `referral`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`referral/outbound`](referral/outbound/) (package `referral_outbound`) | Part of `referral`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`stripe_inbox`](stripe_inbox/AGENTS.md) | Part of billing: the Stripe event inbox. |
| [`stripe_inbox/core`](stripe_inbox/core/AGENTS.md) (package `stripe_inbox_core`) | Part of `stripe_inbox`: the domain: models, ports and services. No I/O. |
| [`stripe_inbox/inbound`](stripe_inbox/inbound/AGENTS.md) (package `stripe_inbox_inbound`) | Part of `stripe_inbox`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`stripe_inbox/outbound`](stripe_inbox/outbound/AGENTS.md) (package `stripe_inbox_outbound`) | Part of `stripe_inbox`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`teammate_billing`](teammate_billing/AGENTS.md) | Part of agent teammates: their wakes, the runs of their brain, by the server's clock. |
| [`teammate_billing/core`](teammate_billing/core/AGENTS.md) (package `teammate_billing_core`) | Part of `teammate_billing`: the domain: models, ports and services. No I/O. |
| [`teammate_billing/outbound`](teammate_billing/outbound/AGENTS.md) (package `teammate_billing_outbound`) | Part of `teammate_billing`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`usage_ledger`](usage_ledger/AGENTS.md) | Usage ledger family: metered use that is not a model call, priced once; [core](usage_ledger/core/AGENTS.md), [outbound](usage_ledger/outbound/AGENTS.md). |
| [`usage_ledger/core`](usage_ledger/core/AGENTS.md) (package `usage_ledger_core`) | Part of `usage_ledger`: the domain: models and ports. No I/O. |
| [`usage_ledger/outbound`](usage_ledger/outbound/AGENTS.md) (package `usage_ledger_outbound`) | Part of `usage_ledger`: the Postgres ledger behind the core's port. |

## Recipes

- Add a crate here: create `crates/billing/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.
